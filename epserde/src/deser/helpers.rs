/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Helpers for deserialization.

use super::{DeserEpsInner, DeserFullInner, SliceWithPos, read::*};
use crate::deser;
use crate::traits::*;
use core::mem::MaybeUninit;
use core::ptr::NonNull;

use crate::deser::DeserType;

#[cfg(not(feature = "std"))]
use alloc::{
    alloc::{alloc, alloc_zeroed},
    vec::Vec,
};
#[cfg(feature = "std")]
use std::alloc::{alloc, alloc_zeroed};

/// The maximum number of bytes preallocated in checked mode on the basis of
/// a length read from the input, if there is no hint on the length of the
/// input or the hint is smaller.
const CHECKED_PREALLOC_BYTES: usize = 1 << 16;

/// Returns the number of elements of type `T` to preallocate in checked mode
/// for a sequence of `len` elements, given a hint on the number of bytes left
/// in the input, if available (see [`ReadWithPos::__remaining_hint`]).
///
/// At most the maximum between [`CHECKED_PREALLOC_BYTES`] and the hint are
/// preallocated (but at least one element), so memory usage is proportional
/// to the length of the input. This is the policy of all vectors: a vector
/// fitting in this bound is allocated at once, and any other vector grows as
/// its elements are read.
const fn checked_prealloc_len<T>(len: usize, remaining: Option<usize>) -> usize {
    let size = core::mem::size_of::<T>();
    let bytes = match remaining {
        Some(remaining) if remaining > CHECKED_PREALLOC_BYTES => remaining,
        _ => CHECKED_PREALLOC_BYTES,
    };
    let max = if size == 0 {
        usize::MAX
    } else if bytes / size == 0 {
        1
    } else {
        bytes / size
    };
    if len < max { len } else { max }
}

/// Checks that `bytes` contains valid values of the zero-copy type `T`, as
/// established by [`ZeroCopy::is_valid_bits`], which validates all of them in
/// a single call.
///
/// The length of `bytes` must be a multiple of the size of `T`. Nothing is
/// inspected if every bit pattern is a valid value of `T` (see
/// [`ZeroCopy::ANY_BITS`]), so in that case the check takes constant time.
///
/// Values of zero-sized types are not inspected. This is correct because no
/// zero-copy type is uninhabited: zero-copy types are `repr(C)`, and an enum
/// without variants cannot be `repr(C)`, so the only value of a zero-sized
/// zero-copy type, which has no bytes, is valid.
#[inline(always)]
pub(crate) fn check_zero_bits<T: ZeroCopy>(bytes: &[u8]) -> deser::Result<()> {
    if T::ANY_BITS || core::mem::size_of::<T>() == 0 || T::is_valid_bits(bytes) {
        Ok(())
    } else {
        Err(deser::Error::InvalidValue(core::any::type_name::<T>()))
    }
}

/// Full-copy deserializes a zero-copy structure.
///
/// In checked mode (see [`ReadWithPos::CHECKED`]), the values are
/// validated with [`ZeroCopy::is_valid_bits`].
pub fn deser_full_zero<T: ZeroCopy, B: ReadWithPos>(backend: &mut B) -> deser::Result<T> {
    // The data is copied, so its address is irrelevant
    backend.skip_padding::<T>()?;
    let mut buf = MaybeUninit::<T>::uninit();
    let ptr = buf.as_mut_ptr() as *mut u8;
    if B::CHECKED {
        // In checked mode read_exact must not see uninitialized memory.
        // The memory is zeroed in place, as moving a MaybeUninit<T> does
        // not preserve the padding of T.
        //
        // SAFETY: ptr points to the size_of::<T>() bytes of buf
        unsafe { ptr.write_bytes(0, core::mem::size_of::<T>()) };
    }
    // SAFETY: ptr points to the size_of::<T>() bytes of buf. In checked mode
    // they have just been zeroed; in unchecked mode they are uninitialized,
    // and the promise of the unchecked backend is that read_exact does not
    // read the buffer it receives.
    let slice = unsafe { core::slice::from_raw_parts_mut(ptr, core::mem::size_of::<T>()) };
    backend.read_exact(slice)?;
    if B::CHECKED {
        check_zero_bits::<T>(slice)?;
    }
    // SAFETY: in checked mode the bytes, which were initialized before the
    // read, have just been validated as a value of T; in unchecked mode the
    // promise of the unchecked backend is that read_exact filled the buffer
    // with a valid value of T.
    Ok(unsafe { buf.assume_init() })
}

/// Full-copy deserializes a vector of zero-copy structures.
///
/// In checked mode (see [`ReadWithPos::CHECKED`]), the values are
/// validated with [`ZeroCopy::is_valid_bits`].
///
/// Note that this method uses a single [`ReadNoStd::read_exact`] call to read
/// the entire vector, unless it reads in checked mode a vector longer than the
/// input might be.
// The attribute makes it possible to keep the resulting vector in registers when
// it is an element of another vector: otherwise, it is written in memory and
// immediately read with registers of a different size, which is slow
#[inline(always)]
pub fn deser_full_vec_zero<T: ZeroCopy, B: ReadWithPos>(backend: &mut B) -> deser::Result<Vec<T>> {
    let len = usize::_deser_full_inner(backend)?;
    // The data is copied, so its address is irrelevant
    backend.skip_padding::<T>()?;
    // Compute the layout explicitly so we never rely on a panicking allocator to
    // reject an implausible length. For zero-sized types the size is zero.
    let Ok(layout) = core::alloc::Layout::array::<T>(len) else {
        return Err(deser::Error::CapacityOverflow);
    };
    let num_bytes = layout.size();
    let mut res: Vec<T> = Vec::new();
    if num_bytes != 0 {
        if B::CHECKED {
            // If the vector fits in the hint on the length of the input, or it
            // is short, we allocate it at once; otherwise, we read in chunks,
            // so memory usage is proportional to the length of the input, and a
            // corrupted length cannot cause a large allocation.
            let chunk_len = checked_prealloc_len::<T>(len, backend.__remaining_hint());
            if chunk_len != len {
                // A separate vector, so res is never in memory
                let mut chunked = Vec::new();
                read_in_chunks(backend, &mut chunked, len, chunk_len)?;
                return Ok(chunked);
            }
        }
        // The memory is allocated here, and not by the vector, as the code is
        // smaller, and when the resulting vector is an element of another
        // vector it remains in registers. In checked mode read_exact must not
        // see uninitialized memory, so we have to zero the memory.
        //
        // SAFETY: the layout has nonzero size, as num_bytes is not zero
        let ptr = unsafe {
            if B::CHECKED {
                alloc_zeroed(layout)
            } else {
                alloc(layout)
            }
        } as *mut T;
        if ptr.is_null() {
            return Err(deser::Error::CapacityOverflow);
        }
        // SAFETY: the memory has been allocated by the global allocator with
        // the layout of an array of len elements of type T. The length is set
        // only after reading, so no reference to uninitialized values of type
        // T is ever created.
        res = unsafe { Vec::from_raw_parts(ptr, 0, len) };
        // SAFETY: the memory contains num_bytes bytes. In checked mode they
        // have just been zeroed; in unchecked mode they are uninitialized, and
        // the promise of the unchecked backend is that read_exact does not read
        // the buffer it receives.
        let bytes = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, num_bytes) };
        backend.read_exact(bytes)?;
        if B::CHECKED {
            check_zero_bits::<T>(bytes)?;
        }
    }
    // SAFETY: if the vector contains no bytes, it is empty, or its elements are
    // zero-sized: then their only value is valid, and the capacity is the
    // maximum one. Otherwise, the capacity is len, and in checked mode the bytes
    // of all elements, which were initialized before the read, have just been
    // validated as values of T; in unchecked mode the promise of the unchecked
    // backend is that read_exact filled the buffer with len valid values of T.
    unsafe { res.set_len(len) };
    Ok(res)
}

/// Reads in checked mode `len` elements of nonzero size, at most `chunk_len` at
/// a time, and appends them to a vector.
#[cold]
#[inline(never)]
fn read_in_chunks<T: ZeroCopy, B: ReadWithPos>(
    backend: &mut B,
    res: &mut Vec<T>,
    len: usize,
    chunk_len: usize,
) -> deser::Result<()> {
    let mut remaining = len;
    while remaining != 0 {
        let n = remaining.min(chunk_len);
        res.try_reserve(n)
            .map_err(|_| deser::Error::CapacityOverflow)?;
        let spare = res.spare_capacity_mut();
        let chunk_bytes = n * core::mem::size_of::<T>();
        // SAFETY: the spare capacity contains at least n elements, that is,
        // chunk_bytes bytes, and MaybeUninit<T> has the same layout as T. The
        // bytes are zeroed before the slice is created, as read_exact must not
        // see uninitialized memory.
        let bytes = unsafe {
            core::ptr::write_bytes(spare.as_mut_ptr() as *mut u8, 0, chunk_bytes);
            core::slice::from_raw_parts_mut(spare.as_mut_ptr() as *mut u8, chunk_bytes)
        };
        backend.read_exact(bytes)?;
        check_zero_bits::<T>(bytes)?;
        // SAFETY: the bytes of n more elements, which were initialized before
        // the read, have just been validated as values of T
        unsafe { res.set_len(res.len() + n) };
        remaining -= n;
    }
    Ok(())
}

/// Full-copy deserializes a vector of deep-copy structures.
pub fn deser_full_vec_deep<T: DeepCopy + DeserFullInner, B: ReadWithPos>(
    backend: &mut B,
) -> deser::Result<Vec<T>> {
    read_vec(backend, |backend| T::_deser_full_inner(backend))
}

/// ε-copy deserializes a reference to a zero-copy structure backed by the slice
/// of `backend`.
///
/// In checked mode (see [`ReadWithPos::CHECKED`]), the values are
/// validated with [`ZeroCopy::is_valid_bits`]. If the address of the value is
/// not sufficiently aligned for `T`, the function returns [`AlignmentError`].
///
/// [`AlignmentError`]: deser::Error::AlignmentError
pub fn deser_eps_zero<'a, T: ZeroCopy, const CHECKED: bool>(
    backend: &mut SliceWithPos<'a, CHECKED>,
) -> deser::Result<&'a T> {
    // Even for zero-sized types we must consume the alignment padding written by
    // serialization, or the stream desynchronizes.
    backend.skip_padding::<T>()?;
    Ok(&eps_values(backend, 1)?[0])
}

/// ε-copy deserializes a reference to a slice of zero-copy structures backed by
/// the slice of `backend`.
///
/// In checked mode (see [`ReadWithPos::CHECKED`]), the values are
/// validated with [`ZeroCopy::is_valid_bits`]. If the address of the values is
/// not sufficiently aligned for `T`, the function returns [`AlignmentError`].
///
/// [`AlignmentError`]: deser::Error::AlignmentError
pub fn deser_eps_slice_zero<'a, T: ZeroCopy, const CHECKED: bool>(
    backend: &mut SliceWithPos<'a, CHECKED>,
) -> deser::Result<&'a [T]> {
    let len = usize::_deser_full_inner(backend)?;
    backend.skip_padding::<T>()?;
    eps_values(backend, len)
}

/// ε-copy deserializes a vector of deep-copy structures.
pub fn deser_eps_vec_deep<'a, T: DeepCopy + DeserEpsInner, const CHECKED: bool>(
    backend: &mut SliceWithPos<'a, CHECKED>,
) -> deser::Result<Vec<DeserType<'a, T>>> {
    read_vec(backend, |backend| T::_deser_eps_inner(backend))
}

/// Returns a reference to a sequence of `len` zero-copy values starting at the
/// current position, which must follow the padding for `T`, and moves the
/// position after the sequence.
///
/// In both modes, the address of the values is tested, and [`AlignmentError`]
/// is returned if it is not sufficiently aligned for `T`. Then, in checked mode
/// (see [`ReadWithPos::CHECKED`]), the values are validated with
/// [`ZeroCopy::is_valid_bits`].
///
/// [`AlignmentError`]: deser::Error::AlignmentError
fn eps_values<'a, T: ZeroCopy, const CHECKED: bool>(
    backend: &mut SliceWithPos<'a, CHECKED>,
    len: usize,
) -> deser::Result<&'a [T]> {
    if core::mem::size_of::<T>() == 0 {
        // SAFETY: T is zero-sized (see the from_raw_parts docs), and its only
        // value is valid, as no zero-copy type is uninhabited (see
        // check_zero_bits)
        return Ok(unsafe { core::slice::from_raw_parts(NonNull::dangling().as_ref(), len) });
    }
    // We do not use ok_or, as the errors would be built and dropped at each
    // call, and dropping them may be a function call
    let Some(bytes) = len.checked_mul(core::mem::size_of::<T>()) else {
        return Err(deser::Error::CapacityOverflow);
    };
    let Some(block) = backend.data.get(..bytes) else {
        return Err(deser::Error::ReadError);
    };
    // A misaligned reference is undefined behavior, so the address is tested
    // before creating it; it is tested before validating the values, too, so
    // misaligned data is rejected without scanning it
    let ptr = block.as_ptr();
    if ptr.addr() % core::mem::align_of::<T>() != 0 {
        return Err(deser::Error::AlignmentError);
    }
    if CHECKED {
        check_zero_bits::<T>(block)?;
    }
    // SAFETY: the block contains the bytes of len values of T, at an address
    // aligned for T, as just tested, and it lives for 'a; T is zero-copy, so
    // its values can be referenced in place. In checked mode the bytes have
    // just been validated as values of T; in unchecked mode the promise of
    // the unchecked backend is that they are valid values of T.
    let data = unsafe { core::slice::from_raw_parts(ptr as *const T, len) };
    backend.skip(bytes)?;
    Ok(data)
}

/// Reads a length, and then as many elements using the given closure.
///
/// This function must not be marked `#[inline(always)]`: inlining it at every
/// level of nested vectors makes deserialization much slower.
fn read_vec<B: ReadWithPos, U>(
    backend: &mut B,
    mut read: impl FnMut(&mut B) -> deser::Result<U>,
) -> deser::Result<Vec<U>> {
    let len = usize::_deser_full_inner(backend)?;
    let mut res = Vec::new();
    // In checked mode the length comes from untrusted input, so we limit
    // preallocation (see checked_prealloc_len) and let the vector grow as
    // elements are read.
    let prealloc = if B::CHECKED {
        checked_prealloc_len::<U>(len, backend.__remaining_hint())
    } else {
        len
    };
    res.try_reserve_exact(prealloc)
        .map_err(|_| deser::Error::CapacityOverflow)?;
    // With the question mark operator the element would be copied more times
    #[allow(clippy::question_mark)]
    loop {
        // The elements are written directly in the spare capacity: the inner
        // loop contains neither a test of the capacity nor the code growing
        // the vector, and it is several times faster than invoking push
        let start = res.len();
        let n = Ord::min(len - start, res.capacity() - start);
        let ptr: *mut U = res.as_mut_ptr();
        for i in start..start + n {
            match read(backend) {
                // SAFETY: i is smaller than the capacity, so the element is
                // written in the memory of the vector, which is not
                // reallocated in this loop, and the first i + 1 elements are
                // initialized
                Ok(value) => unsafe {
                    ptr.add(i).write(value);
                    res.set_len(i + 1);
                },
                Err(error) => return Err(error),
            }
        }
        if res.len() == len {
            return Ok(res);
        }
        // Returning an error here, as above, would make the loop slower
        res.reserve(1);
    }
}
