/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![cfg(feature = "derive")]

//! Vectors of deep-copy elements own exactly the elements read so far, also
//! when they grow, and when reading an element fails.

use anyhow::Result;
use core::cell::Cell;
use epserde::prelude::*;

std::thread_local! {
    /// The number of elements dropped by the current test.
    static DROPS: Cell<usize> = const { Cell::new(0) };
}

/// Returns the result of a function, and the number of elements it dropped.
fn count_drops<T>(f: impl FnOnce() -> T) -> (T, usize) {
    DROPS.set(0);
    let res = f();
    (res, DROPS.get())
}

#[derive(Epserde, Debug)]
#[epserde(deep_copy)]
struct Counted {
    index: u64,
    flag: bool,
}

impl Drop for Counted {
    fn drop(&mut self) {
        DROPS.set(DROPS.get() + 1);
    }
}

/// An element whose size is zero.
#[derive(Epserde, Debug)]
#[epserde(deep_copy)]
struct Empty {}

impl Drop for Empty {
    fn drop(&mut self) {
        DROPS.set(DROPS.get() + 1);
    }
}

/// Lengths for which the vector is allocated at once, and for which it grows
/// when the length of the input is not known.
fn lengths() -> [usize; 5] {
    let long = if cfg!(miri) { 5_000 } else { 100_000 };
    [0, 1, 100, 4_097, long]
}

fn serialize(len: usize) -> Result<AlignedCursor> {
    let values: Vec<_> = (0..len as u64)
        .map(|index| Counted { index, flag: true })
        .collect();
    let mut cursor = <AlignedCursor>::new();
    values.serialize(&mut cursor)?;
    Ok(cursor)
}

fn check(values: &[Counted], len: usize) {
    assert_eq!(values.len(), len);
    assert!(
        values
            .iter()
            .enumerate()
            .all(|(i, value)| value.index == i as u64 && value.flag)
    );
}

#[test]
fn test_elements() -> Result<()> {
    for len in lengths() {
        let cursor = serialize(len)?;
        let bytes = cursor.as_bytes();
        let (values, drops) = count_drops(|| <Vec<Counted>>::deserialize_full(&mut &bytes[..]));
        assert_eq!(drops, 0);
        check(&values?, len);
        assert_eq!(DROPS.get(), len);

        // SAFETY: the bytes come from serialization
        let (values, drops) =
            count_drops(|| unsafe { <Vec<Counted>>::deserialize_full_unchecked(&mut &bytes[..]) });
        assert_eq!(drops, 0);
        check(&values?, len);
        assert_eq!(DROPS.get(), len);

        let (values, drops) = count_drops(|| <Vec<Counted>>::deserialize_eps(bytes));
        assert_eq!(drops, 0);
        check(&values?, len);
        assert_eq!(DROPS.get(), len);
    }
    Ok(())
}

#[test]
fn test_error() -> Result<()> {
    for len in lengths().into_iter().skip(1) {
        // The last byte is the flag of the last element
        let cursor = serialize(len)?;
        let mut bytes = cursor.as_bytes().to_vec();
        bytes[cursor.len() - 1] = 2;
        let (res, drops) = count_drops(|| <Vec<Counted>>::deserialize_full(&mut &bytes[..]));
        assert!(res.is_err());
        assert_eq!(drops, len - 1);

        let cursor = <AlignedCursor>::from_slice(&bytes);
        let (res, drops) =
            count_drops(|| <Vec<Counted>>::deserialize_eps(cursor.as_bytes()).map(|_| ()));
        assert!(res.is_err());
        assert_eq!(drops, len - 1);
    }
    Ok(())
}

#[test]
fn test_zero_sized() -> Result<()> {
    for len in lengths() {
        let values: Vec<_> = (0..len).map(|_| Empty {}).collect();
        let mut cursor = <AlignedCursor>::new();
        values.serialize(&mut cursor)?;
        drop(values);
        let (values, drops) =
            count_drops(|| <Vec<Empty>>::deserialize_full(&mut cursor.as_bytes()));
        assert_eq!(drops, 0);
        assert_eq!(values?.len(), len);
        assert_eq!(DROPS.get(), len);
    }
    Ok(())
}
