/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Helpers for deserialization.

use super::SliceWithPos;
use super::{DeserEpsInner, DeserFullInner, read::*};
use crate::deser;
use crate::traits::*;
use core::mem::MaybeUninit;
use core::ptr::NonNull;

use crate::deser::DeserType;

#[cfg(not(feature = "std"))]
use alloc::{alloc::alloc_zeroed, vec::Vec};
#[cfg(feature = "std")]
use std::alloc::alloc_zeroed;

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
/// established by [`CopyType::is_valid_bits`], which validates all of them in
/// a single call.
///
/// The length of `bytes` must be a multiple of the size of `T`. Nothing is
/// inspected if every bit pattern is a valid value of `T` (see
/// [`CopyType::ANY_BITS`]), so in that case the check takes constant time.
///
/// Values of zero-sized types are not inspected. This is correct because no
/// zero-copy type is uninhabited: zero-copy types are `repr(C)`, and an enum
/// without variants cannot be `repr(C)`, so the only value of a zero-sized
/// zero-copy type, which has no bytes, is valid.
#[inline(always)]
pub(crate) fn check_zero_bits<T: CopyType>(bytes: &[u8]) -> deser::Result<()> {
    if T::ANY_BITS || core::mem::size_of::<T>() == 0 || T::is_valid_bits(bytes) {
        Ok(())
    } else {
        Err(deser::Error::InvalidValue(core::any::type_name::<T>()))
    }
}

/// Full-copy deserializes a zero-copy structure.
///
/// In checked mode (see [`ReadWithPos::is_checked`]), the values are
/// validated with [`CopyType::is_valid_bits`].
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_full_zero<T: ZeroCopy>(backend: &mut impl ReadWithPos) -> deser::Result<T> {
    // The data is copied, so its address is irrelevant
    backend.skip_padding::<T>()?;
    unsafe {
        let mut buf = MaybeUninit::<T>::uninit();
        let ptr = buf.as_mut_ptr() as *mut u8;
        if backend.is_checked() {
            // In checked mode read_exact must not see uninitialized memory.
            // The memory is zeroed in place, as moving a MaybeUninit<T> does
            // not preserve the padding of T.
            ptr.write_bytes(0, core::mem::size_of::<T>());
        }
        let slice = core::slice::from_raw_parts_mut(ptr, core::mem::size_of::<T>());
        backend.read_exact(slice)?;
        if backend.is_checked() {
            check_zero_bits::<T>(slice)?;
        }
        Ok(buf.assume_init())
    }
}

/// Full-copy deserializes a vector of zero-copy structures.
///
/// In checked mode (see [`ReadWithPos::is_checked`]), the values are
/// validated with [`CopyType::is_valid_bits`].
///
/// Note that this method uses a single [`ReadNoStd::read_exact`] call to read
/// the entire vector, unless it reads in checked mode a vector longer than the
/// input might be.
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_full_vec_zero<T: ZeroCopy>(
    backend: &mut impl ReadWithPos,
) -> deser::Result<Vec<T>> {
    let len = unsafe { usize::_deser_full_inner(backend) }?;
    // The data is copied, so its address is irrelevant
    backend.skip_padding::<T>()?;
    // Compute the byte count explicitly so we never rely on a panicking
    // allocator to reject an implausible length. For zero-sized types the
    // product is zero.
    let num_bytes = len
        .checked_mul(core::mem::size_of::<T>())
        .ok_or(deser::Error::CapacityOverflow)?;
    let mut res: Vec<T> = Vec::new();
    if backend.is_checked() && num_bytes != 0 {
        // In checked mode read_exact must not see uninitialized memory, so
        // we have to zero the memory before reading. If the vector fits in
        // the hint on the length of the input, or it is short, we allocate it
        // at once; otherwise, we read in chunks, so memory usage is
        // proportional to the length of the input, and a corrupted length
        // cannot cause a large allocation.
        let chunk_len = checked_prealloc_len::<T>(len, backend.__remaining_hint());
        if chunk_len == len {
            let layout =
                core::alloc::Layout::array::<T>(len).map_err(|_| deser::Error::CapacityOverflow)?;
            // SAFETY: the layout has nonzero size, as num_bytes is not zero
            let ptr = unsafe { alloc_zeroed(layout) } as *mut T;
            if ptr.is_null() {
                return Err(deser::Error::CapacityOverflow);
            }
            // SAFETY: the memory has been allocated by the global allocator
            // with the layout of an array of len elements of type T
            let mut res = unsafe { Vec::from_raw_parts(ptr, 0, len) };
            // SAFETY: the memory contains num_bytes zeroed bytes
            let bytes = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, num_bytes) };
            backend.read_exact(bytes)?;
            check_zero_bits::<T>(bytes)?;
            // SAFETY: read_exact filled all len elements, which are valid
            unsafe { res.set_len(len) };
            return Ok(res);
        }
        let mut remaining = len;
        while remaining != 0 {
            let n = remaining.min(chunk_len);
            res.try_reserve(n)
                .map_err(|_| deser::Error::CapacityOverflow)?;
            let spare = res.spare_capacity_mut();
            let chunk_bytes = n * core::mem::size_of::<T>();
            // SAFETY: the spare capacity contains at least n elements, that
            // is, chunk_bytes bytes, and MaybeUninit<T> has the same layout
            // as T. The bytes are zeroed before the slice is created.
            let bytes = unsafe {
                core::ptr::write_bytes(spare.as_mut_ptr() as *mut u8, 0, chunk_bytes);
                core::slice::from_raw_parts_mut(spare.as_mut_ptr() as *mut u8, chunk_bytes)
            };
            backend.read_exact(bytes)?;
            check_zero_bits::<T>(bytes)?;
            // SAFETY: read_exact filled n more elements, which are valid.
            unsafe { res.set_len(res.len() + n) };
            remaining -= n;
        }
        return Ok(res);
    }
    res.try_reserve_exact(len)
        .map_err(|_| deser::Error::CapacityOverflow)?;
    // Read into the spare capacity, so no reference to uninitialized values
    // of type T is ever created, and set the length only afterwards.
    let spare = res.spare_capacity_mut();
    // SAFETY: the spare capacity contains at least len elements, and
    // MaybeUninit<T> has the same layout as T. Note that the byte buffer is
    // uninitialized, which is covered by the read_exact caveat in the
    // Deserialize contract.
    let bytes =
        unsafe { core::slice::from_raw_parts_mut(spare.as_mut_ptr() as *mut u8, num_bytes) };
    backend.read_exact(bytes)?;
    // SAFETY: read_exact filled all len elements.
    unsafe { res.set_len(len) };

    Ok(res)
}

/// Full-copy deserializes a vector of deep-copy structures.
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_full_vec_deep<T: DeepCopy + DeserFullInner>(
    backend: &mut impl ReadWithPos,
) -> deser::Result<Vec<T>> {
    // SAFETY: the caller guarantees the safety requirements
    unsafe { read_vec(backend, |backend| T::_deser_full_inner(backend)) }
}

/// ε-copy deserializes a reference to a zero-copy structure backed by the `data`
/// field of `backend`.
///
/// In checked mode (see [`ReadWithPos::is_checked`]), the values are
/// validated with [`CopyType::is_valid_bits`].
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_eps_zero<'a, T: for<'b> ZeroCopy<DeserType<'b> = &'b T>>(
    backend: &mut SliceWithPos<'a>,
) -> deser::Result<&'a T> {
    // Even for zero-sized types we must consume the alignment padding written by
    // serialization, or the stream desynchronizes.
    backend.align::<T>()?;
    // SAFETY: the caller guarantees the safety requirements
    Ok(unsafe { &eps_values(backend, 1)?[0] })
}

/// ε-copy deserializes a reference to a slice of zero-copy structures backed by
/// the `data` field of `backend`.
///
/// In checked mode (see [`ReadWithPos::is_checked`]), the values are
/// validated with [`CopyType::is_valid_bits`].
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_eps_slice_zero<'a, T: ZeroCopy>(
    backend: &mut SliceWithPos<'a>,
) -> deser::Result<&'a [T]> {
    let len = unsafe { usize::_deser_full_inner(backend) }?;
    backend.align::<T>()?;
    // SAFETY: the caller guarantees the safety requirements
    unsafe { eps_values(backend, len) }
}

/// ε-copy deserializes a vector of deep-copy structures.
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
pub unsafe fn deser_eps_vec_deep<'a, T: DeepCopy + DeserEpsInner>(
    backend: &mut SliceWithPos<'a>,
) -> deser::Result<Vec<DeserType<'a, T>>> {
    // SAFETY: the caller guarantees the safety requirements
    unsafe { read_vec(backend, |backend| T::_deser_eps_inner(backend)) }
}

/// Returns a reference to a sequence of `len` zero-copy values starting at the
/// current position, which must be already aligned for `T`, and moves the
/// position after the sequence.
///
/// # Safety
///
/// See the documentation of [`Deserialize`].
///
/// [`Deserialize`]: super::Deserialize#safety
unsafe fn eps_values<'a, T: ZeroCopy>(
    backend: &mut SliceWithPos<'a>,
    len: usize,
) -> deser::Result<&'a [T]> {
    if core::mem::size_of::<T>() == 0 {
        // SAFETY: T is zero-sized (see the from_raw_parts docs)
        return Ok(unsafe { core::slice::from_raw_parts(NonNull::dangling().as_ref(), len) });
    }
    let bytes = len
        .checked_mul(core::mem::size_of::<T>())
        .ok_or(deser::Error::CapacityOverflow)?;
    let block = backend.data.get(..bytes).ok_or(deser::Error::ReadError)?;
    if backend.is_checked() {
        check_zero_bits::<T>(block)?;
    }
    let (pre, data, after) = unsafe { block.align_to::<T>() };
    if !pre.is_empty() {
        return Err(deser::Error::AlignmentError);
    }
    debug_assert!(after.is_empty());
    backend.skip(bytes)?;
    Ok(data)
}

/// Reads a length, and then as many elements using the given closure.
///
/// This function must not be marked `#[inline(always)]`: inlining it at every
/// level of nested vectors makes deserialization much slower.
///
/// # Safety
///
/// The data must start with a length written by the serialization of a sequence
/// (see the documentation of [`Deserialize`]).
///
/// [`Deserialize`]: super::Deserialize#safety
unsafe fn read_vec<B: ReadWithPos, U>(
    backend: &mut B,
    mut read: impl FnMut(&mut B) -> deser::Result<U>,
) -> deser::Result<Vec<U>> {
    let len = unsafe { usize::_deser_full_inner(backend)? };
    let mut res = Vec::new();
    // In checked mode the length comes from untrusted input, so we limit
    // preallocation (see checked_prealloc_len) and let the vector grow as
    // elements are read.
    let prealloc = if backend.is_checked() {
        checked_prealloc_len::<U>(len, backend.__remaining_hint())
    } else {
        len
    };
    res.try_reserve_exact(prealloc)
        .map_err(|_| deser::Error::CapacityOverflow)?;
    for _ in 0..len {
        res.push(read(backend)?);
    }
    Ok(res)
}
