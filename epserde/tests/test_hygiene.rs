/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Methods of traits in the scope of a type deriving `Epserde` are not called
//! by the generated code in place of those of the standard library.

#![cfg(feature = "derive")]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use anyhow::Result;
use epserde::prelude::*;

// These methods take the receiver by value, so they have the precedence over
// those of Iterator, which take it by reference

trait ByValueAll<'a>: Sized {
    fn all<F: FnMut(&'a [u8]) -> bool>(self, _: F) -> bool {
        true
    }
}

impl<'a> ByValueAll<'a> for core::slice::ChunksExact<'a, u8> {}

trait ByValuePosition<'a, T: 'a>: Sized {
    fn position<F: FnMut(&'a T) -> bool>(self, _: F) -> Option<usize> {
        Some(0)
    }
}

impl<'a, T> ByValuePosition<'a, T> for core::slice::Iter<'a, T> {}

#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
struct Flag {
    flag: bool,
}

#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
enum Choice {
    A,
    B(bool),
}

// Serializes a value, and checks that setting any of the bytes of the value to
// 255 yields an error or a different value
fn check<T: ZeroCopy + Serialize + DeserializeFull + PartialEq + core::fmt::Debug>(
    value: T,
) -> Result<usize> {
    let mut data = Vec::new();
    let len = value.serialize(&mut data)?;
    assert_eq!(T::deserialize_full(&mut data.as_slice())?, value);
    let mut errors = 0;
    for i in len - core::mem::size_of::<T>()..len {
        let mut data = data.clone();
        data[i] = 255;
        errors += T::deserialize_full(&mut data.as_slice()).is_err() as usize;
    }
    Ok(errors)
}

#[test]
fn test_validation_with_intruder() -> Result<()> {
    assert!([0_u8].chunks_exact(1).all(|_| false));
    assert_eq!([0_u8].iter().position(|_| false), Some(0));

    assert_eq!(check(Flag { flag: true })?, 1);
    let tag_bytes = core::mem::size_of::<Choice>() - 4;
    assert_eq!(check(Choice::A)?, tag_bytes);
    assert_eq!(check(Choice::B(true))?, tag_bytes + 1);
    Ok(())
}
