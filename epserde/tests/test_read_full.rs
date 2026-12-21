/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests for read_full, whose size is used only to allocate memory.

use anyhow::Result;
use epserde::{deser, prelude::*};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

/// An allocator recording the allocations of the current thread.
struct Recording;

thread_local! {
    /// The number of allocations (or reallocations) of at least 10000 bytes.
    static NUM_LARGE: Cell<usize> = const { Cell::new(0) };
    /// The size of the largest allocation (or reallocation).
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

fn record(size: usize) {
    if size >= 10_000 {
        NUM_LARGE.set(NUM_LARGE.get() + 1);
    }
    LARGEST.set(LARGEST.get().max(size));
}

// SAFETY: all methods forward to the system allocator
unsafe impl GlobalAlloc for Recording {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record(new_size);
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Recording = Recording;

/// Calls a function, and returns its result, the number of large allocations,
/// and the size of the largest one.
fn recording<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    NUM_LARGE.set(0);
    LARGEST.set(0);
    let result = f();
    (result, NUM_LARGE.get(), LARGEST.get())
}

/// Serializes a value.
fn ser(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    value.serialize(&mut bytes)?;
    Ok(bytes)
}

/// A vector occupying more than 64 KiB, which is the size up to which a vector
/// is always allocated at once.
fn long_vec() -> Vec<u64> {
    (0..20_000).collect()
}

#[test]
fn test_any_size() -> Result<()> {
    /// Checks that the result does not depend on the size.
    fn check<T: Serialize + DeserializeFull + PartialEq + core::fmt::Debug>(
        value: &T,
    ) -> Result<()> {
        let bytes = ser(value)?;
        let len = bytes.len();
        for size in [0, 1, len / 2, len - 1, len, len + 1, 2 * len, usize::MAX] {
            assert_eq!(T::read_full(&mut &bytes[..], size)?, *value, "size {size}");
        }
        Ok(())
    }
    check(&1_u64)?;
    check(&"abc".to_string())?;
    check(&vec!["a".to_string(), "bc".to_string()])?;
    check(&vec![None, Some(1_u8)])?;
    check(&long_vec())
}

// The data after the structure is left in the reader
#[test]
fn test_sequence() -> Result<()> {
    let mut bytes = ser(&long_vec())?;
    bytes.extend(ser(&1_u64)?);
    let mut reader = &bytes[..];
    let len = bytes.len();
    assert_eq!(<Vec<u64>>::read_full(&mut reader, len)?, long_vec());
    assert_eq!(u64::read_full(&mut reader, len)?, 1);
    assert!(reader.is_empty());
    Ok(())
}

#[test]
fn test_single_allocation() -> Result<()> {
    let v = long_vec();
    let bytes = ser(&v)?;
    let (result, num_large, largest) =
        recording(|| <Vec<u64>>::read_full(&mut &bytes[..], bytes.len()));
    assert_eq!(result?, v);
    assert_eq!(num_large, 1);
    assert_eq!(largest, size_of_val(v.as_slice()));

    // Without the size, the vector grows as it is read
    let (result, num_large, _) = recording(|| <Vec<u64>>::deserialize_full(&mut &bytes[..]));
    assert_eq!(result?, v);
    assert!(num_large > 1);
    Ok(())
}

#[test]
fn test_corrupted_length() -> Result<()> {
    let mut bytes = ser(&long_vec())?;
    let mut backend = SliceWithPos::new(&bytes);
    deser::__check_header::<Vec<u64>>(&mut backend)?;
    let start = backend.pos();
    let len = 1_usize << 27;
    bytes[start..start + size_of::<usize>()].copy_from_slice(&len.to_ne_bytes());

    let (result, _, largest) = recording(|| <Vec<u64>>::read_full(&mut &bytes[..], bytes.len()));
    assert!(matches!(typed(result), Err(deser::Error::ReadError)));
    // The vector might grow once before the end of the input is reached
    assert!(largest <= 2 * bytes.len(), "{largest}");
    Ok(())
}

#[test]
fn test_invalid() -> Result<()> {
    let mut bytes = ser(&vec![true; 100])?;
    let len = bytes.len();
    bytes[len - 1] = 2;
    assert!(matches!(
        typed(<Vec<bool>>::read_full(&mut &bytes[..], len)),
        Err(deser::Error::InvalidValue("bool"))
    ));
    Ok(())
}
