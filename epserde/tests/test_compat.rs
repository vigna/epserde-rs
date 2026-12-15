/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Compatibility with data serialized by previous versions.
//!
//! The files in the directory compat have been written on a 64-bit
//! little-endian platform by ε-serde 0.13.2, using the types and the values
//! defined here. If you add a file, note that type hashes depend on module
//! paths, so the program writing it must define the types at the top level of a
//! crate named test_compat, as this one.

#![cfg(all(
    feature = "checked",
    feature = "derive",
    feature = "std",
    target_pointer_width = "64",
    target_endian = "little"
))]

use anyhow::Result;
use epserde::prelude::*;

/// A zero-copy structure with padding.
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padded {
    a: u8,
    b: u32,
}

/// A zero-copy structure without padding.
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Point {
    x: u32,
    y: f32,
    flag: [bool; 4],
}

/// A zero-copy enum without padding.
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum Tagged {
    A(u8) = 3,
    B(bool) = Self::B_TAG,
    C { c: [u8; 1] },
}

impl Tagged {
    const B_TAG: u8 = 7;
}

/// A deep-copy enum.
#[derive(Epserde, Debug, PartialEq, Clone)]
enum Item {
    Empty,
    Flag(bool),
    Named { name: String, id: Option<char> },
}

/// A deep-copy structure with a replaceable parameter.
#[derive(Epserde, Debug, PartialEq, Clone)]
struct Data<T> {
    points: T,
    tagged: Vec<Tagged>,
    items: Vec<Item>,
    nested: Vec<Vec<u64>>,
    name: Box<str>,
    range: core::ops::Range<u16>,
    phantom: core::marker::PhantomData<u64>,
}

fn padded() -> Vec<Padded> {
    vec![Padded { a: 1, b: 2 }, Padded { a: 3, b: u32::MAX }]
}

fn data() -> Data<Vec<Point>> {
    let point = |x| Point {
        x,
        y: x as f32 / 2.0,
        flag: [true, false, false, true],
    };
    Data {
        points: (0..5).map(point).collect(),
        tagged: vec![Tagged::A(1), Tagged::B(true), Tagged::C { c: [2] }],
        items: vec![
            Item::Empty,
            Item::Flag(true),
            Item::Named {
                name: "item".to_string(),
                id: Some('ε'),
            },
        ],
        nested: vec![vec![1, 2, 3], vec![], vec![u64::MAX]],
        name: "data".into(),
        range: 3..7,
        phantom: core::marker::PhantomData,
    }
}

const PADDED: &[u8] = include_bytes!("compat/padded.eps");
const DATA: &[u8] = include_bytes!("compat/data.eps");

#[test]
fn test_read_padded() -> Result<()> {
    let cursor = <AlignedCursor>::from_slice(PADDED);
    let bytes = cursor.as_bytes();
    assert_eq!(
        <Vec<Padded>>::deserialize_full_checked(&mut &bytes[..])?,
        padded()
    );
    assert_eq!(<Vec<Padded>>::deserialize_eps_checked(bytes)?, padded());
    Ok(())
}

// The bytes written differ from those written by ε-serde 0.13.2 at most in the
// padding, which is now always zero
#[test]
fn test_write_padded() -> Result<()> {
    let mut cursor = <AlignedCursor>::new();
    padded().serialize_checked(&mut cursor)?;
    let mut expected = PADDED.to_vec();
    let start = expected.len() - size_of::<[Padded; 2]>();
    for element in expected[start..].chunks_mut(size_of::<Padded>()) {
        element[1..4].fill(0);
    }
    assert_eq!(cursor.as_bytes(), expected);
    Ok(())
}

#[test]
fn test_read_data() -> Result<()> {
    type D = Data<Vec<Point>>;
    let cursor = <AlignedCursor>::from_slice(DATA);
    let bytes = cursor.as_bytes();
    assert_eq!(D::deserialize_full_checked(&mut &bytes[..])?, data());
    // SAFETY: the data has been written by the unchecked methods
    let full = unsafe { D::deserialize_full_unchecked(&mut &bytes[..])? };
    assert_eq!(full, data());
    let eps = D::deserialize_eps_checked(bytes)?;
    assert_eq!(eps.points, data().points);
    assert_eq!(eps.tagged, data().tagged);
    assert_eq!(eps.name, data().name);
    Ok(())
}

// The checked methods write the same bytes, so ε-serde 0.13.2 can read them
#[test]
fn test_write_data() -> Result<()> {
    let mut cursor = <AlignedCursor>::new();
    data().serialize_checked(&mut cursor)?;
    assert_eq!(cursor.as_bytes(), DATA);
    Ok(())
}
