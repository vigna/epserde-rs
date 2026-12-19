/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Helpers for serialization.

use super::{SerInner, WriteWithNames};
use crate::ser;
use crate::traits::*;
use core::mem::{ManuallyDrop, MaybeUninit, size_of, size_of_val};

#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

/// Checks that the type is [zero-copy at runtime], panicking otherwise.
///
/// # Panics
///
/// Panics if `V` is declared as zero-copy but its [`SerInner::IS_ZERO_COPY`]
/// constant is false.
///
/// [zero-copy at runtime]: SerInner::IS_ZERO_COPY
#[inline]
pub fn check_zero_copy<V: SerInner>() {
    if !V::IS_ZERO_COPY {
        panic!(
            "Cannot serialize type {} declared as zero-copy as it is not zero-copy",
            core::any::type_name::<V>()
        );
    }
}

/// Checks at compile time that the constants [`SerInner::NO_PADDING`] and
/// [`ZeroCopy::NO_PADDING_BYTES`] of a zero-copy type are equal.
#[inline(always)]
pub(crate) fn check_no_padding<V: ZeroCopy>() {
    const {
        assert!(
            <V as SerInner>::NO_PADDING == <V as ZeroCopy>::NO_PADDING_BYTES,
            "the constants SerInner::NO_PADDING and ZeroCopy::NO_PADDING_BYTES of a zero-copy type must be equal"
        )
    };
}

/// Serializes a zero-copy structure checking [that the type is actually
/// zero-copy] and [aligning the stream beforehand].
///
/// The structure is written by [`WriteWithNames::write_values`]: padding bytes
/// are written as zeros.
///
/// [that the type is actually zero-copy]: SerInner::IS_ZERO_COPY
/// [aligning the stream beforehand]: WriteWithNames::align
#[inline]
pub fn ser_zero<V: ZeroCopy>(backend: &mut impl WriteWithNames, value: &V) -> ser::Result<()> {
    check_zero_copy::<V>();
    backend.align::<V>()?;
    backend.write_values(core::slice::from_ref(value))
}

/// Serializes a slice of zero-copy structures by encoding its length first, and
/// then its bytes properly [aligned].
///
/// The slice is written by [`WriteWithNames::write_values`]: if the type has no
/// padding, the entire slice is written with a single call; otherwise, it is
/// copied to a buffer, in chunks, and its padding bytes are written as zeros.
///
/// Here we check [that the type is actually zero-copy].
///
/// [aligned]: WriteWithNames::align
/// [that the type is actually zero-copy]: SerInner::IS_ZERO_COPY
#[inline]
pub fn ser_slice_zero<V: ZeroCopy>(
    backend: &mut impl WriteWithNames,
    data: &[V],
) -> ser::Result<()> {
    check_zero_copy::<V>();

    let len = data.len();
    backend.write("len", &len)?;
    backend.align::<V>()?;
    backend.write_values(data)
}

/// Returns the memory representation of a slice of values of a zero-copy type
/// without padding.
///
/// # Panics
///
/// Panics if the type has padding.
#[inline(always)]
pub(crate) fn bytes_of<V: ZeroCopy>(values: &[V]) -> &[u8] {
    assert!(V::NO_PADDING_BYTES);
    // SAFETY: V is a zero-copy type without padding (the constant must be
    // correct by the contract of ZeroCopy), so all the bytes of the memory
    // representation are initialized
    unsafe { core::slice::from_raw_parts(values.as_ptr() as *const u8, size_of_val(values)) }
}

/// Returns the memory representation of a slice of values of a zero-copy type
/// with padding, whose padding bytes are uninitialized.
#[inline(always)]
fn uninit_bytes_of<V: ZeroCopy>(values: &[V]) -> &[MaybeUninit<u8>] {
    // SAFETY: the bytes are those of the slice, and they might be
    // uninitialized, but MaybeUninit<u8> makes no assumption on them, and has
    // no alignment requirements
    unsafe {
        core::slice::from_raw_parts(
            values.as_ptr() as *const MaybeUninit<u8>,
            size_of_val(values),
        )
    }
}

/// Passes to the given function, in order and in one or more pieces, the memory
/// representation of a slice of values of a zero-copy type with padding,
/// replacing padding bytes with zeros.
///
/// A single value that is not large is copied to a buffer on the stack; see
/// [`write_many_clearing_padding`] for the other cases.
#[inline]
pub(crate) fn write_clearing_padding<V: ZeroCopy>(
    values: &[V],
    pos: usize,
    mut write: impl FnMut(&[u8]) -> ser::Result<()>,
) -> ser::Result<()> {
    /// The maximum size of the values copied to a buffer on the stack.
    const MAX_SIZE: usize = 1 << 10;

    if size_of::<V>() > MAX_SIZE || values.len() != 1 {
        return write_many_clearing_padding(values, pos, write);
    }
    let mut buffer = MaybeUninit::<V>::uninit();
    // SAFETY: the bytes are those of the buffer, and MaybeUninit<u8> makes no
    // assumption on them, and has no alignment requirements
    let bytes = unsafe {
        core::slice::from_raw_parts_mut(buffer.as_mut_ptr() as *mut MaybeUninit<u8>, size_of::<V>())
    };
    bytes.copy_from_slice(uninit_bytes_of(values));
    values[0].clear_padding_bytes(bytes);
    // SAFETY: the bytes that are not padding have been copied from a value, and
    // padding bytes have been written by clear_padding_bytes (which is correct
    // by the contract of ZeroCopy), so all bytes are initialized
    write(unsafe { core::slice::from_raw_parts(bytes.as_ptr() as *const u8, bytes.len()) })
}

/// Passes to the given function, in order and in one or more pieces, the memory
/// representation of a slice of values of a zero-copy type with padding,
/// replacing padding bytes with zeros.
///
/// The values are copied to a buffer using masks whose zeros correspond to
/// padding bytes (see [`PaddingMasks`]), and then the content of the buffer is
/// passed to the function. A type has a mask for each of its *padding kinds*:
/// two values have the same padding kind only if their padding bytes are at the
/// same positions, so, for example, all values of a structure without enums
/// have the same kind, and the kind of an enum depends on the variant.
///
/// The pieces are the blocks of the output, assuming that the first one starts
/// at position `pos`, as files are written faster in this way: thus, a value
/// might be split between two pieces. The size of the buffer is at most that of
/// a block plus that of a value.
///
/// If there is not enough memory for the buffer, the size of a block is halved
/// until the allocation succeeds, or the buffer can be on the stack.
fn write_many_clearing_padding<V: ZeroCopy>(
    values: &[V],
    pos: usize,
    mut write: impl FnMut(&[u8]) -> ser::Result<()>,
) -> ser::Result<()> {
    /// The size of a block, if there is enough memory.
    const MAX_BLOCK_SIZE: usize = 1 << 17;
    /// The minimum size of a block.
    const MIN_BLOCK_SIZE: usize = 1 << 9;
    /// The size of the buffer on the stack, used for short slices, or if there
    /// is not enough memory.
    const STACK_SIZE: usize = 1 << 10;

    // A type with padding is not zero-sized
    let size = size_of::<V>();
    let len = size_of_val(values);
    let mut stack_buffer = [MaybeUninit::uninit(); STACK_SIZE];
    let mut heap_buffer: Vec<u8> = Vec::new();
    let mut block_size = MAX_BLOCK_SIZE;
    let buffer = loop {
        // The last value of a block might end in the next one
        let buffer_len = len.min(block_size + size);
        if buffer_len <= STACK_SIZE {
            break &mut stack_buffer[..buffer_len];
        }
        if block_size == MIN_BLOCK_SIZE {
            // The values are large, and there is no smaller buffer: a failure
            // is handled as that of any other allocation
            heap_buffer.reserve_exact(buffer_len);
        } else if heap_buffer.try_reserve_exact(buffer_len).is_err() {
            block_size /= 2;
            continue;
        }
        break &mut heap_buffer.spare_capacity_mut()[..buffer_len];
    };

    let masks = PaddingMasks::new(values);
    let mut values = values;
    let mut pos = pos;
    // The number of bytes at the start of the buffer still to be written
    let mut filled = 0;
    while !values.is_empty() {
        // The values necessary to reach the end of the block, which is never
        // reached by the bytes already in the buffer
        let missing = block_size - pos % block_size - filled;
        let (chunk, rest) = values.split_at(missing.div_ceil(size).min(values.len()));
        let chunk_len = size_of_val(chunk);
        masks.copy(chunk, &mut buffer[filled..][..chunk_len]);
        values = rest;
        filled += chunk_len;
        // The number of bytes after the end of the last complete block, which
        // are kept in the buffer and written with the next values, if any
        let left = if rest.is_empty() {
            0
        } else {
            (pos + filled) % block_size
        };
        let written = filled - left;
        // SAFETY: the bytes have been initialized by PaddingMasks::copy
        write(unsafe { core::slice::from_raw_parts(buffer.as_ptr() as *const u8, written) })?;
        buffer.copy_within(written..filled, 0);
        pos += written;
        filled = left;
    }
    Ok(())
}

/// Masks for the bytes of the values of a zero-copy type with padding: bytes
/// that are zero correspond to padding bytes.
enum PaddingMasks {
    /// No masks, as there are too few values for masks to be useful, or the
    /// padding kinds of the type are too many, or unknown.
    None,
    /// The type has a single padding kind: a mask for consecutive values, whose
    /// length is a multiple of the size of the type (see
    /// [`single_mask_len`]).
    Single(Vec<u8>),
    /// A mask for each padding kind, one after the other; their number is
    /// extended to a power of two with masks that are not used.
    ByKind(Vec<u8>),
}

impl PaddingMasks {
    /// Creates the masks for the given values.
    fn new<V: ZeroCopy>(values: &[V]) -> Self {
        /// The maximum number of kinds for which masks are used.
        const MAX_KINDS: usize = 1 << 6;
        /// The maximum overall length of the masks of types with more than one
        /// padding kind.
        const MAX_MASKS_LEN: usize = 1 << 13;

        let size = size_of::<V>();
        // Computing masks takes time, so they must be used several times
        let max_len = size_of_val(values) / 4;
        match V::__PADDING_KINDS {
            0 => Self::None,
            1 => {
                let mask_len = single_mask_len(size, size_of_val(values));
                if mask_len > max_len {
                    return Self::None;
                }
                let mut mask = vec![0; mask_len];
                for mask in mask.chunks_exact_mut(size) {
                    write_padding_mask::<V>(0, mask);
                }
                Self::Single(mask)
            }
            kinds if kinds <= MAX_KINDS => {
                let masks_len = kinds.next_power_of_two() * size;
                if masks_len > max_len.min(MAX_MASKS_LEN) {
                    return Self::None;
                }
                let mut masks = vec![0; masks_len];
                for (kind, mask) in masks.chunks_exact_mut(size).take(kinds).enumerate() {
                    write_padding_mask::<V>(kind, mask);
                }
                Self::ByKind(masks)
            }
            _ => Self::None,
        }
    }

    /// Copies the memory representation of the given values, which must have
    /// the type passed to [`new`], to a slice of bytes of the same length,
    /// replacing padding bytes with zeros, so that all the bytes of the slice
    /// are initialized.
    ///
    /// [`new`]: PaddingMasks::new
    fn copy<V: ZeroCopy>(&self, values: &[V], bytes: &mut [MaybeUninit<u8>]) {
        let size = size_of::<V>();
        let source = uninit_bytes_of(values);
        match self {
            Self::None => {
                for ((value, source), bytes) in values
                    .iter()
                    .zip(source.chunks_exact(size))
                    .zip(bytes.chunks_exact_mut(size))
                {
                    bytes.copy_from_slice(source);
                    value.clear_padding_bytes(bytes);
                }
            }
            Self::Single(mask) => copy_with_mask(source, mask, bytes),
            Self::ByKind(masks) => copy_by_kind(values, masks, bytes),
        }
    }
}

/// Returns the length of the mask of a type of given size with a single padding
/// kind, which is a multiple of the size, for a sequence of values of given
/// length in bytes.
///
/// If possible, the length is also a multiple of the number of bytes copied by
/// an iteration of the vectorized loop of [`copy_masked`], as the remaining
/// bytes are copied more slowly. Longer masks are faster, but take longer to
/// compute.
const fn single_mask_len(size: usize, len: usize) -> usize {
    /// Four vector registers of 64 bytes.
    const ITERATION_SIZE: usize = 1 << 8;
    /// The minimum length of the mask for long sequences.
    const LONG_MASK_LEN: usize = 1 << 12;

    let min_len = if len >= 16 * LONG_MASK_LEN {
        LONG_MASK_LEN
    } else {
        ITERATION_SIZE * 2
    };
    // The least common multiple of the two sizes
    let shift = ITERATION_SIZE
        .trailing_zeros()
        .saturating_sub(size.trailing_zeros());
    let common_multiple = size << shift;
    if common_multiple <= LONG_MASK_LEN {
        min_len.next_multiple_of(common_multiple)
    } else {
        min_len.next_multiple_of(size)
    }
}

/// Copies the source to a slice of bytes of the same length using a mask (see
/// [`copy_masked`]), which is repeated as necessary.
///
/// This function must not be inlined: the compiler might not know that the
/// slices do not overlap, and then the loop might not be vectorized, which
/// makes copying values of some sizes several times slower.
#[inline(never)]
fn copy_with_mask(source: &[MaybeUninit<u8>], mask: &[u8], bytes: &mut [MaybeUninit<u8>]) {
    for (source, bytes) in source.chunks(mask.len()).zip(bytes.chunks_mut(mask.len())) {
        copy_masked(source, mask, bytes);
    }
}

/// Copies the memory representation of the given values to a slice of bytes of
/// the same length using the masks of their padding kinds, which are one after
/// the other.
///
/// This function must not be inlined, for the same reason as
/// [`copy_with_mask`].
#[inline(never)]
fn copy_by_kind<V: ZeroCopy>(values: &[V], masks: &[u8], bytes: &mut [MaybeUninit<u8>]) {
    /// The number of bytes copied at a time.
    const STEP: usize = 16;
    /// The minimum size of the values copied one by one.
    const MIN_SIZE: usize = 12;
    /// The size of the buffer for the masks of smaller values.
    const BUFFER_SIZE: usize = 1 << 10;

    let size = size_of::<V>();
    // As the number of masks is a power of two, the kind can be reduced modulo
    // that number, which does not change it, but makes it possible for the
    // compiler to omit bounds checks
    let num_masks = V::__PADDING_KINDS.next_power_of_two();
    let masks = &masks[..num_masks * size];
    let mask_of = |value: &V| {
        let kind = value.__padding_kind() & (num_masks - 1);
        &masks[kind * size..][..size]
    };
    let source = uninit_bytes_of(values);

    if size >= MIN_SIZE {
        for ((value, source), bytes) in values
            .iter()
            .zip(source.chunks_exact(size))
            .zip(bytes.chunks_exact_mut(size))
        {
            let mask = mask_of(value);
            let mut start = 0;
            // Copies of constant length are vectorized more easily
            while size - start >= STEP {
                let end = start + STEP;
                copy_masked(
                    &source[start..end],
                    &mask[start..end],
                    &mut bytes[start..end],
                );
                start = end;
            }
            copy_masked(&source[start..], &mask[start..], &mut bytes[start..]);
        }
    } else {
        // The masks of several values are copied to a buffer, so that the bytes
        // of the values are copied by a single vectorized loop
        let mut buffer = [0; BUFFER_SIZE];
        let len = BUFFER_SIZE / size;
        let buffer = &mut buffer[..len * size];
        for ((values, source), bytes) in values
            .chunks(len)
            .zip(source.chunks(buffer.len()))
            .zip(bytes.chunks_mut(buffer.len()))
        {
            for (value, mask) in values.iter().zip(buffer.chunks_exact_mut(size)) {
                mask.copy_from_slice(mask_of(value));
            }
            copy_masked(source, buffer, bytes);
        }
    }
}

/// Writes a mask for the bytes of the values of given padding kind, which is
/// zero at the positions of padding bytes.
fn write_padding_mask<V: ZeroCopy>(kind: usize, mask: &mut [u8]) {
    mask.fill(u8::MAX);
    // SAFETY: MaybeUninit<u8> has the same layout as u8, and
    // __clear_padding_of_kind writes only zeros, so the mask remains
    // initialized
    let mask = unsafe {
        core::slice::from_raw_parts_mut(mask.as_mut_ptr() as *mut MaybeUninit<u8>, mask.len())
    };
    V::__clear_padding_of_kind(kind, mask);
}

/// Copies the bytes corresponding to nonzero bytes of the mask, and writes
/// zeros in place of the others.
#[inline(always)]
fn copy_masked(source: &[MaybeUninit<u8>], mask: &[u8], bytes: &mut [MaybeUninit<u8>]) {
    // This loop is vectorized by the compiler, but on most architectures only
    // if the source is read unconditionally, as done by the pattern &source
    for ((byte, &source), &mask) in bytes.iter_mut().zip(source).zip(mask) {
        *byte = if mask != 0 {
            source
        } else {
            MaybeUninit::new(0)
        };
    }
}

/// Returns the number of padding kinds of a field of type `F` of a zero-copy
/// type, or zero if it is unknown. Used by the code generated by the Epserde
/// derive macro.
#[doc(hidden)]
pub const fn __padding_kinds<F: ZeroCopy>() -> usize {
    if F::NO_PADDING_BYTES {
        1
    } else {
        F::__PADDING_KINDS
    }
}

/// Returns the number of padding kinds of a sequence of values of type `T` with
/// a fixed number of elements, or zero if it is unknown: it is known only if
/// the elements have a single kind.
pub(crate) const fn padding_kinds_of_elements<T: ZeroCopy>() -> usize {
    if __padding_kinds::<T>() == 1 { 1 } else { 0 }
}

/// Returns the padding kind of a field of a zero-copy type. Used by the code
/// generated by the Epserde derive macro.
#[doc(hidden)]
#[inline(always)]
pub fn __padding_kind<F: ZeroCopy>(field: &F) -> usize {
    if __padding_kinds::<F>() <= 1 {
        0
    } else {
        field.__padding_kind()
    }
}

/// Returns the padding kind of a field of a packed structure as
/// [`__padding_kind`]. Used by the code generated by the Epserde derive macro.
///
/// # Safety
///
/// The pointer must be valid for reads, and it must point to a value of type
/// `F`, but it does not need to be aligned.
#[doc(hidden)]
#[inline(always)]
pub unsafe fn __packed_padding_kind<F: ZeroCopy>(field: *const F) -> usize {
    if __padding_kinds::<F>() <= 1 {
        0
    } else {
        // SAFETY: the caller guarantees that the pointer is valid. Zero-copy
        // types implement Copy; in any case, the copy is not dropped
        let field = ManuallyDrop::new(unsafe { field.read_unaligned() });
        field.__padding_kind()
    }
}

/// Calls [`ZeroCopy::clear_padding_bytes`] on consecutive values.
#[inline]
pub(crate) fn clear_elements<T: ZeroCopy>(elements: &[T], bytes: &mut [MaybeUninit<u8>]) {
    // A type with padding is not zero-sized
    if !T::NO_PADDING_BYTES {
        for (element, bytes) in elements.iter().zip(bytes.chunks_exact_mut(size_of::<T>())) {
            element.clear_padding_bytes(bytes);
        }
    }
}

/// Calls [`ZeroCopy::__clear_padding_of_kind`] on consecutive values of a type
/// with a single padding kind.
pub(crate) fn clear_elements_of_single_kind<T: ZeroCopy>(bytes: &mut [MaybeUninit<u8>]) {
    if !T::NO_PADDING_BYTES {
        for bytes in bytes.chunks_exact_mut(size_of::<T>()) {
            T::__clear_padding_of_kind(0, bytes);
        }
    }
}

/// Writes zeros to the given range of a slice of bytes. Used by the code
/// generated by the Epserde derive macro.
#[doc(hidden)]
#[inline(always)]
pub fn __clear_bytes(bytes: &mut [MaybeUninit<u8>], start: usize, end: usize) {
    bytes[start..end].fill(MaybeUninit::new(0));
}

/// Clears the padding of a field of a zero-copy type, whose memory
/// representation is at the start of a slice of bytes. Used by the code
/// generated by the Epserde derive macro.
#[doc(hidden)]
#[inline(always)]
pub fn __clear_field<F: ZeroCopy>(field: &F, bytes: &mut [MaybeUninit<u8>]) {
    if !F::NO_PADDING_BYTES {
        field.clear_padding_bytes(&mut bytes[..size_of::<F>()]);
    }
}

/// Clears the padding of a field of given padding kind of a zero-copy type as
/// [`__clear_field`]. Used by the code generated by the Epserde derive macro.
#[doc(hidden)]
pub fn __clear_field_of_kind<F: ZeroCopy>(kind: usize, bytes: &mut [MaybeUninit<u8>]) {
    if !F::NO_PADDING_BYTES {
        F::__clear_padding_of_kind(kind, &mut bytes[..size_of::<F>()]);
    }
}

/// Clears the padding of a field of a packed structure as [`__clear_field`].
/// Used by the code generated by the Epserde derive macro.
///
/// # Safety
///
/// The pointer must be valid for reads, and it must point to a value of type
/// `F`, but it does not need to be aligned.
#[doc(hidden)]
#[inline(always)]
pub unsafe fn __clear_packed_field<F: ZeroCopy>(field: *const F, bytes: &mut [MaybeUninit<u8>]) {
    if !F::NO_PADDING_BYTES {
        // SAFETY: the caller guarantees that the pointer is valid. Zero-copy
        // types implement Copy; in any case, the copy is not dropped
        let field = ManuallyDrop::new(unsafe { field.read_unaligned() });
        __clear_field::<F>(&field, bytes);
    }
}

/// Serializes a slice of deep-copy structures by encoding
/// its length first, and then the contents item by item.
#[inline]
pub fn ser_slice_deep<V: SerInner>(
    backend: &mut impl WriteWithNames,
    data: &[V],
) -> ser::Result<()> {
    let len = data.len();
    backend.write("len", &len)?;
    for item in data.iter() {
        backend.write("item", item)?;
    }
    Ok(())
}
