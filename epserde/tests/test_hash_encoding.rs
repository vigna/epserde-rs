/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The type and alignment hashes feed bytes to the hasher only through
//! Hasher::write, so they do not depend on the encoding of the standard Hash
//! implementations, which might change with the compiler.

use core::hash::Hasher;
use core::marker::PhantomData;
use core::num::NonZeroU32;
use core::ops::{
    Bound, ControlFlow, Range, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive,
};
use epserde::prelude::*;
use epserde::traits::{AlignHash, CryptoHasher, TypeHash};
#[cfg(feature = "std")]
use std::hash::{BuildHasherDefault, DefaultHasher};

/// A hasher recording the bytes passed to [`Hasher::write`], and panicking on
/// all the other methods writing data.
#[derive(Default)]
struct WriteOnly(Vec<u8>);

macro_rules! panic_on {
    ($($method:ident: $ty:ty),*) => {
        $(
            fn $method(&mut self, _: $ty) {
                panic!(concat!(stringify!($method), " called: the encoding is not pinned"));
            }
        )*
    };
}

impl Hasher for WriteOnly {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        unreachable!()
    }

    panic_on!(
        write_u8: u8, write_u16: u16, write_u32: u32, write_u64: u64, write_u128: u128,
        write_usize: usize, write_i8: i8, write_i16: i16, write_i32: i32, write_i64: i64,
        write_i128: i128, write_isize: isize
    );
}

/// Checks that the type hash and the alignment hash of `T` use only
/// Hasher::write, and that they are the hashes computed by CryptoHasher.
fn check<T: TypeHash + AlignHash + ?Sized>() {
    let mut recorder = WriteOnly::default();
    T::type_hash(&mut recorder);
    let mut hasher = CryptoHasher::new();
    T::type_hash(&mut hasher);
    let mut expected = CryptoHasher::new();
    expected.write(&recorder.0);
    assert_eq!(hasher.finalize(), expected.finalize());

    let mut recorder = WriteOnly::default();
    T::align_hash(&mut recorder, &mut 0);
    let mut hasher = CryptoHasher::new();
    T::align_hash(&mut hasher, &mut 0);
    let mut expected = CryptoHasher::new();
    expected.write(&recorder.0);
    assert_eq!(hasher.finalize(), expected.finalize());
}

/// Checks the type hash only, for types without an alignment hash.
fn check_type<T: TypeHash + ?Sized>() {
    let mut recorder = WriteOnly::default();
    T::type_hash(&mut recorder);
    let mut hasher = CryptoHasher::new();
    T::type_hash(&mut hasher);
    let mut expected = CryptoHasher::new();
    expected.write(&recorder.0);
    assert_eq!(hasher.finalize(), expected.finalize());
}

/// A marker mentioning function pointers, raw pointers, and references.
type Marker = PhantomData<(fn(u8, u16) -> *const str, &'static u32, &'static mut u8)>;

#[derive(Epserde, Debug, PartialEq)]
struct Deep<A, const B: bool, const C: char, const I: i8, const U: u128> {
    a: A,
    v: Vec<Box<str>>,
    p: Marker,
}

#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
struct Zero<const N: usize> {
    a: u8,
    b: [u64; N],
}

#[allow(dead_code)]
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, u16)]
#[epserde(zero_copy)]
enum ZeroEnum {
    A(u8) = 3,
    B { x: u32, y: Zero<2> } = 9,
}

#[allow(dead_code)]
#[derive(Epserde, Debug, PartialEq)]
enum DeepEnum {
    A,
    B(Box<[u32]>),
    C { s: Option<String> },
}

#[test]
fn test_standard_types() {
    check::<u8>();
    check::<i128>();
    check::<usize>();
    check::<f64>();
    check::<bool>();
    check::<char>();
    check::<()>();
    check::<NonZeroU32>();
    check_type::<String>();
    check::<Box<str>>();
    check_type::<str>();
    check_type::<&str>();
    check_type::<Vec<u32>>();
    check::<Box<[u32]>>();
    check_type::<[u32]>();
    check_type::<&[u32]>();
    check::<[u16; 7]>();
    check::<(u32, u32, u32)>();
    check::<Option<Box<[u8]>>>();
    check::<Result<u8, Box<str>>>();
    check::<PhantomData<u32>>();
    check::<Range<u32>>();
    check::<RangeFrom<u32>>();
    check::<RangeInclusive<u32>>();
    check::<RangeTo<u32>>();
    check::<RangeToInclusive<u32>>();
    check::<RangeFull>();
    check::<Bound<u32>>();
    check::<ControlFlow<u32, Box<str>>>();
    check_type::<fn(u8) -> u32>();
    check_type::<*const str>();
    check_type::<&u32>();
    check_type::<&mut u32>();
}

#[cfg(feature = "std")]
#[test]
fn test_hasher_types() {
    check::<BuildHasherDefault<DefaultHasher>>();
    check_type::<DefaultHasher>();
}

#[test]
fn test_derived_types() {
    check::<Deep<u32, true, 'x', -3, { u128::MAX - 1 }>>();
    check::<Zero<3>>();
    check::<ZeroEnum>();
    check::<DeepEnum>();
}
