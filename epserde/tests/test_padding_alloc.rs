/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests that zero-copy types with padding can be serialized when there is
//! little memory for the buffer used to replace padding with zeros.

#![cfg(all(feature = "derive", feature = "std"))]

use anyhow::Result;
use epserde::{prelude::*, ser::SerInner, ser::WriterWithPos};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// An allocator failing on the current thread for allocations larger than a
/// limit, except for zeroed memory, which is used for masks.
struct Limited;

thread_local! {
    static LIMIT: Cell<usize> = const { Cell::new(usize::MAX) };
    /// The size of the largest successful allocation since the last call to
    /// with_limit.
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: all methods forward to the system allocator, or return null
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() > LIMIT.get() {
            return core::ptr::null_mut();
        }
        LARGEST.set(LARGEST.get().max(layout.size()));
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller satisfies the requirements of the method
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Limited = Limited;

/// Calls a function with a limit on the size of allocations, and returns its
/// result and the size of the largest allocation.
fn with_limit<T>(limit: usize, f: impl FnOnce() -> T) -> (T, usize) {
    LARGEST.set(0);
    LIMIT.set(limit);
    let result = f();
    LIMIT.set(usize::MAX);
    (result, LARGEST.get())
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padded {
    a: u8,
    b: u32,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum Data {
    Empty,
    Byte(u8),
    Words(u32, u32),
}

/// Checks that the result of serialization does not depend on the available
/// memory, and that the size of the largest allocation is the expected one for
/// each limit.
fn check<T: ZeroCopy>(values: Vec<T>, limits: &[(usize, usize)]) -> Result<()>
where
    Vec<T>: SerInner,
{
    let mut expected = vec![];
    // SAFETY: the types of the tests have derived implementations
    unsafe { SerInner::_ser_inner(&values, &mut WriterWithPos::new(&mut expected))? };
    let mut bytes = vec![0xFF; expected.len()];
    for &(limit, largest) in limits {
        bytes.fill(0xFF);
        let mut out = &mut bytes[..];
        let (result, actual) = with_limit(limit, || {
            // SAFETY: the types of the tests have derived implementations
            unsafe { SerInner::_ser_inner(&values, &mut WriterWithPos::new(&mut out)) }
        });
        result?;
        assert!(out.is_empty());
        assert!(bytes == expected, "limit {limit}");
        assert_eq!(actual, largest, "limit {limit}");
    }
    Ok(())
}

#[test]
fn test_little_memory() -> Result<()> {
    const KIB: usize = 1 << 10;
    // Miri is slow, so it runs only the limits for which few values are enough
    let (len, start) = if cfg!(miri) { (500, 4) } else { (100_000, 0) };
    // The second element is the size of a block plus that of a value (8 bytes),
    // or zero if the buffer is on the stack
    let limits = [
        (usize::MAX, 128 * KIB + 8),
        (128 * KIB, 64 * KIB + 8),
        (64 * KIB + 8, 64 * KIB + 8),
        (10_000, 8 * KIB + 8),
        (2000, KIB + 8),
        (1000, 0),
        (0, 0),
    ];
    let structs = (0..len as u32).map(|i| Padded { a: i as u8, b: i });
    check(structs.collect(), &limits[start..])?;
    let enums = (0..len as u32).map(|i| match i % 3 {
        0 => Data::Empty,
        1 => Data::Byte(i as u8),
        _ => Data::Words(i, 1),
    });
    // The size of a value is 12 bytes, so the third limit is too small for a
    // block of 64 KiB
    let mut limits = limits.map(|(limit, size)| (limit, if size == 0 { 0 } else { size + 4 }));
    limits[2].1 = 32 * KIB + 12;
    check(enums.collect(), &limits[start..])
}

#[test]
fn test_short() -> Result<()> {
    let padded = |len: u32| (0..len).map(|i| Padded { a: i as u8, b: i }).collect();
    // Short vectors do not need memory, and the buffer is never larger than the
    // values
    check(padded(2), &[(usize::MAX, 0), (0, 0)])?;
    check(padded(128), &[(usize::MAX, 0), (0, 0)])?;
    check(padded(129), &[(usize::MAX, 129 * 8), (0, 0)])?;
    check(padded(1000), &[(usize::MAX, 8000), (0, 0)])
}

#[test]
#[cfg_attr(miri, ignore = "slow under Miri")]
fn test_little_memory_large_values() -> Result<()> {
    // The size of a value is 8000 bytes
    let values = vec![[Padded { a: 1, b: 2 }; 1000]; 40];
    check(
        values,
        &[(usize::MAX, 139_072), (100_000, 73_536), (9000, 8512)],
    )
}
