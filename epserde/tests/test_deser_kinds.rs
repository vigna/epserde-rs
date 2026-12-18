/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Types supporting a single kind of deserialization, and their propagation
//! through the standard types.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec, vec::Vec};

use anyhow::Result;
use core::hash::Hash;
use epserde::deser::deser_eps_slice_zero;
use epserde::prelude::*;
use epserde::ser::WriteWithNames;

/// Supports ε-copy deserialization only: a view on a sequence of bytes.
#[derive(Debug, PartialEq, Clone, Copy)]
struct EpsOnly<'a>(&'a [u8]);

unsafe impl CopyType for EpsOnly<'_> {
    type Copy = Deep;
}

impl TypeHash for EpsOnly<'_> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "EpsOnly".hash(hasher);
    }
}

impl AlignHash for EpsOnly<'_> {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl SerInner for EpsOnly<'_> {
    type SerType = Self;
    const IS_ZERO_COPY: bool = false;
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        unsafe { WriteWithNames::write(backend, "0", &self.0) }
    }
}

impl HasDeserType for EpsOnly<'_> {
    type DeserType<'b> = EpsOnly<'b>;
    epserde::check_covariance!();
}

impl DeserEpsInner for EpsOnly<'_> {
    const EPS_ALIGN_OF: usize = <Vec<u8>>::EPS_ALIGN_OF;
    unsafe fn _deser_eps_inner<'a>(
        backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        Ok(EpsOnly(unsafe { deser_eps_slice_zero(backend)? }))
    }
}

// SAFETY: serialization writes a slice of bytes, and ε-copy deserialization
// references a slice of bytes, which accepts every bit pattern
unsafe impl Checkable for EpsOnly<'_> {
    epserde::checkable_constants!(&[u8]);
}

/// Supports full-copy deserialization only: it has no deserialization type.
#[derive(Debug, PartialEq, Clone)]
struct FullOnly(Vec<u8>);

unsafe impl CopyType for FullOnly {
    type Copy = Deep;
}

impl TypeHash for FullOnly {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "FullOnly".hash(hasher);
    }
}

impl AlignHash for FullOnly {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl SerInner for FullOnly {
    type SerType = Self;
    const IS_ZERO_COPY: bool = false;
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        unsafe { WriteWithNames::write(backend, "0", &self.0) }
    }
}

impl DeserFullInner for FullOnly {
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(FullOnly(unsafe { <Vec<u8>>::_deser_full_inner(backend)? }))
    }
}

// SAFETY: serialization writes a vector of bytes, and full-copy
// deserialization reads a vector of bytes, which accepts every bit pattern
unsafe impl Checkable for FullOnly {
    epserde::checkable_constants!(Vec<u8>);
}

fn full<T: DeserializeFull>() {}
fn eps<T: DeserializeEps>() {}
fn both<T: Deserialize>() {}

#[test]
fn test_kinds_of_types() {
    both::<Vec<u64>>();
    both::<String>();
    both::<Option<Box<[String]>>>();
    eps::<EpsOnly>();
    eps::<Option<EpsOnly>>();
    eps::<Box<EpsOnly>>();
    eps::<Vec<EpsOnly>>();
    eps::<[EpsOnly; 2]>();
    eps::<core::result::Result<EpsOnly, u8>>();
    full::<FullOnly>();
    full::<Option<FullOnly>>();
    full::<Box<FullOnly>>();
    full::<Vec<FullOnly>>();
    full::<[FullOnly; 2]>();
    full::<core::result::Result<FullOnly, u8>>();
}

fn ser<T: Serialize + Checkable>(value: &T) -> Result<AlignedCursor<Aligned64>> {
    let mut cursor = <AlignedCursor<Aligned64>>::new();
    value.serialize_checked(&mut cursor)?;
    Ok(cursor)
}

/// Checks that both ε-copy deserialization methods return the value.
macro_rules! check_eps {
    ($ty:ty, $value:expr) => {{
        let value: $ty = $value;
        let cursor = ser(&value)?;
        assert_eq!(<$ty>::deserialize_eps_checked(cursor.as_bytes())?, value);
        // SAFETY: the data has been just serialized
        let unchecked = unsafe { <$ty>::deserialize_eps_unchecked(cursor.as_bytes()) }?;
        assert_eq!(unchecked, value);
    }};
}

/// Checks that both full-copy deserialization methods return the value.
macro_rules! check_full {
    ($ty:ty, $value:expr) => {{
        let value: $ty = $value;
        let cursor = ser(&value)?;
        assert_eq!(
            <$ty>::deserialize_full_checked(&mut cursor.as_bytes())?,
            value
        );
        // SAFETY: the data has been just serialized
        let unchecked = unsafe { <$ty>::deserialize_full_unchecked(&mut cursor.as_bytes()) }?;
        assert_eq!(unchecked, value);
    }};
}

#[test]
fn test_eps_only() -> Result<()> {
    let a = [1_u8, 2, 3];
    let b = [4_u8];
    check_eps!(EpsOnly, EpsOnly(&a));
    check_eps!(Option<EpsOnly>, Some(EpsOnly(&a)));
    check_eps!(Option<EpsOnly>, None);
    check_eps!(Box<EpsOnly>, Box::new(EpsOnly(&a)));
    check_eps!(Vec<EpsOnly>, vec![EpsOnly(&a), EpsOnly(&b), EpsOnly(&[])]);
    check_eps!([EpsOnly; 2], [EpsOnly(&a), EpsOnly(&b)]);
    Ok(())
}

#[test]
fn test_full_only() -> Result<()> {
    let a = || FullOnly(vec![1, 2, 3]);
    let b = || FullOnly(vec![4]);
    check_full!(FullOnly, a());
    check_full!(Option<FullOnly>, Some(a()));
    check_full!(Option<FullOnly>, None);
    check_full!(Box<FullOnly>, Box::new(a()));
    check_full!(Vec<FullOnly>, vec![a(), b(), FullOnly(vec![])]);
    check_full!([FullOnly; 2], [a(), b()]);
    Ok(())
}

#[test]
fn test_eps_only_in_memory() -> Result<()> {
    let a = [1_u8, 2, 3];
    let b = [4_u8];
    let value = vec![EpsOnly(&a), EpsOnly(&b)];
    let cursor = ser(&value)?;
    let data = cursor.as_bytes();
    let case = <Vec<EpsOnly>>::read_mem_checked(data, data.len())?;
    assert_eq!(case.uncase(), &value);
    Ok(())
}
