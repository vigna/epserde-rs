/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests, to be run under Miri, checking that MemCase is not affected by two
//! soundness issues of self-referential types, which were first reported for
//! the type Yoke of the yoke crate:
//!
//! - unicode-org/icu4x#2095: a Box is assumed to be the only way to access its
//!   content, so moving a value containing a Box invalidates the references to
//!   the content of the Box stored in the value itself;
//!
//! - unicode-org/icu4x#3696: the references contained in an argument passed by
//!   value are assumed to be valid until the function returns, but if the
//!   function drops the argument, the memory they refer to is deallocated
//!   before.
//!
//! To run the tests using Stacked Borrows:
//!
//! ```bash
//! cargo +nightly miri test --test test_miri_selfref
//! ```
//!
//! Set MIRIFLAGS="-Zmiri-tree-borrows" to use Tree Borrows.
//!
//! The tests need a MemCase with a memory backend, which is built by
//! read_mem_unchecked: as a Vec<i32> is ε-copy deserialized to a &[i32]
//! pointing into the memory owned by the backend, the MemCase is
//! self-referential.

use epserde::prelude::*;

/// Returns a MemCase<Vec<i32>> with a memory backend, so the &[i32] it contains
/// points into the memory owned by the backend. Note that the MemCase is moved
/// out of this function.
fn make() -> anyhow::Result<MemCase<Vec<i32>>> {
    let v: Vec<i32> = vec![1, 2, 3, 4];
    let mut buffer = Vec::new();
    unsafe { v.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mc = unsafe { <Vec<i32>>::read_mem_unchecked(cursor, buffer.len())? };
    Ok(mc)
}

/// Issue #2095: the MemCase is moved out of make(), and then it is read through
/// the reference it contains. Under Stacked Borrows, if the memory is owned by
/// a Box, the move invalidates the reference.
#[test]
fn test_move_then_read() -> anyhow::Result<()> {
    let mc = make()?;
    let s: &[i32] = mc.uncase();
    assert_eq!(s, &[1, 2, 3, 4]);
    assert_eq!(mc.len(), 4);
    assert_eq!(mc[0], 1);
    Ok(())
}

/// Issue #3696: the MemCase is passed by value to this function, which reads it
/// through the reference it contains, and then drops it, deallocating the
/// memory.
fn consume_by_value(mc: MemCase<Vec<i32>>) -> i32 {
    let s: &[i32] = mc.uncase();
    s.iter().sum()
    // mc, with its backend, is dropped here
}

#[test]
fn test_by_value_then_drop() -> anyhow::Result<()> {
    let mc = make()?;
    assert_eq!(consume_by_value(mc), 10);
    Ok(())
}

#[inline(never)]
fn frame_b(mc: MemCase<Vec<i32>>) -> i32 {
    mc.uncase()[3]
}
#[inline(never)]
fn frame_a(mc: MemCase<Vec<i32>>) -> i32 {
    frame_b(mc)
}

#[test]
fn test_by_value_nested_frames() -> anyhow::Result<()> {
    let mc = make()?;
    assert_eq!(frame_a(mc), 4);
    Ok(())
}

// The following tests help in isolating the cause if one of the previous ones
// fails.

/// The same Vec<i32> is ε-copy deserialized without a MemCase, so there is no
/// self-reference. If this test succeeds and the previous ones fail, the cause
/// is the MemCase, or moving it, and not (de)serialization.
#[test]
fn test_control_eps_no_memcase() -> anyhow::Result<()> {
    let v: Vec<i32> = vec![1, 2, 3, 4];
    // Use an AlignedCursor so the bytes meet ε-serde's alignment requirement
    // (a plain Vec<u8> is not guaranteed aligned, which Miri rejects).
    let mut cursor = <AlignedCursor>::new();
    unsafe { v.serialize_unchecked(&mut cursor)? };
    let s: &[i32] = unsafe { <Vec<i32>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(s, &[1, 2, 3, 4]);
    assert_eq!(s.iter().sum::<i32>(), 10);
    Ok(())
}

/// The MemCase is read without moving it after its construction.
#[test]
fn test_control_memcase_in_place() -> anyhow::Result<()> {
    let v: Vec<i32> = vec![1, 2, 3, 4];
    let mut buffer = Vec::new();
    unsafe { v.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mc = unsafe { <Vec<i32>>::read_mem_unchecked(cursor, buffer.len())? };
    let s: &[i32] = mc.uncase();
    assert_eq!(s, &[1, 2, 3, 4]);
    Ok(())
}
