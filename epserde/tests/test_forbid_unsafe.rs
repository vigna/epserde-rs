/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Types deriving `Epserde`, hand-written implementations for deep-copy
//! types, and the safe methods can be used in a crate forbidding unsafe code.
//! The `unsafe` block of `unsafe_assume_covariance!` is in the expansion of a
//! macro of another crate, so the lint `unsafe_code` does not report it.

#![forbid(unsafe_code)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

use anyhow::Result;
use core::hash::Hash;
use epserde::prelude::*;
use epserde::ser::WriteWithNames;

/// A hand-written generic type, whose deserialization type mentions that of
/// its parameter.
#[derive(Debug, PartialEq, Clone)]
struct Holder<T>(T);

impl<T> CopyType for Holder<T> {
    type Copy = Deep;
}

impl<T: TypeHash> TypeHash for Holder<T> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "Holder".hash(hasher);
        T::type_hash(hasher);
    }
}

impl<T: AlignHash> AlignHash for Holder<T> {
    fn align_hash(hasher: &mut impl core::hash::Hasher, offset_of: &mut usize) {
        T::align_hash(hasher, offset_of);
    }
}

impl<T: SerInner> SerInner for Holder<T> {
    type SerType = Holder<T::SerType>;
    const IS_ZERO_COPY: bool = false;
    epserde::chain_constants!(T);
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        WriteWithNames::write(backend, "0", &self.0)
    }
}

impl<T: HasDeserType> HasDeserType for Holder<T> {
    type DeserType<'a> = Holder<DeserType<'a, T>>;
    epserde::unsafe_assume_covariance!(T);
}

impl<T: DeserFullInner> DeserFullInner for Holder<T> {
    fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(Holder(T::_deser_full_inner(backend)?))
    }
}

impl<T: DeserEpsInner> DeserEpsInner for Holder<T> {
    const EPS_ALIGN_OF: usize = T::EPS_ALIGN_OF;
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        Ok(Holder(T::_deser_eps_inner(backend)?))
    }
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Derived<T> {
    data: T,
    len: usize,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Point {
    x: u32,
    y: u32,
}

#[test]
fn test_hand_written_generic_type() -> Result<()> {
    let value = Holder(vec![1u64, 2, 3]);
    let mut cursor = <AlignedCursor>::new();
    value.serialize(&mut cursor)?;

    let full = <Holder<Vec<u64>>>::deserialize_full(&mut cursor.as_bytes())?;
    assert_eq!(full, value);

    let eps = <Holder<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.0, [1, 2, 3]);
    Ok(())
}

#[test]
fn test_derived_types() -> Result<()> {
    let value = Derived {
        data: Holder(vec![Point { x: 0, y: 1 }, Point { x: 2, y: 3 }]),
        len: 2,
    };
    let mut cursor = <AlignedCursor>::new();
    value.serialize(&mut cursor)?;

    let full = <Derived<Holder<Vec<Point>>>>::deserialize_full(&mut cursor.as_bytes())?;
    assert_eq!(full, value);

    let eps = <Derived<Holder<Vec<Point>>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data.0, value.data.0.as_slice());
    assert_eq!(eps.len, 2);
    Ok(())
}
