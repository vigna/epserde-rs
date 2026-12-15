/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Fuzzing of the checked deserialization methods.
//!
//! [`check_input`] turns its input into a serialized instance of [`Owned`]
//! (or of [`PaddedOwned`], which contains types with padding), and
//! deserializes it by full-copy and ε-copy checked deserialization. Neither
//! must cause undefined behavior or panic, and they must agree: either both
//! fail, or both succeed with the same content. In the latter case, unchecked
//! deserialization must return the same content, too, and the serialization
//! of the deserialized value must be deserialized again to the same value.
//!
//! This module is used by the test `test_checked_mutations`, which runs
//! [`check_input`] on deterministic pseudorandom inputs (also under Miri), and
//! by the fuzz target `checked` of the fuzz directory, which reports as a crash
//! every error returned by [`check_input`].

#![allow(dead_code)]

use anyhow::{Result, anyhow, ensure};
use core::fmt::Debug;
use core::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64};
use core::ops::{Bound, ControlFlow, Range, RangeInclusive};
use epserde::deser::DeserType;
use epserde::prelude::*;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// A zero-copy structure with invalid bit patterns and no padding.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
pub struct Point {
    pub x: u16,
    pub valid: bool,
    pub tag: NonZeroU8,
    pub c: char,
}

/// A generic zero-copy structure.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
pub struct Couple<T: ZeroCopy> {
    pub a: T,
    pub b: T,
}

/// A zero-copy enumeration whose variants have the same size, so that it has
/// no padding.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, u32)]
#[epserde(zero_copy, no_padding)]
pub enum Shape {
    Dot(Point),
    Pair(u32, u32),
    Flags([bool; 8]),
    Code { c: char, n: NonZeroU32 },
}

/// A zero-copy enumeration with fields and sparse, negative discriminants.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, i16)]
#[epserde(zero_copy, no_padding)]
pub enum Signed {
    Minus(u16) = -1,
    Five(i16) = 5,
    Big([bool; 2]) = 300,
    Next(NonZeroU16) = 301,
}

/// A field-less zero-copy enumeration with sparse, negative discriminants.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
pub enum Level {
    Low = -7,
    Mid = 250,
    High = 251,
}

/// A packed zero-copy structure without padding, whose fields with invalid
/// bit patterns are at unaligned offsets.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, packed)]
#[epserde(zero_copy, no_padding)]
pub struct Tight {
    pub a: u8,
    pub c: char,
    pub b: bool,
}

/// A deep-copy enumeration.
#[derive(Epserde, Debug, Clone, PartialEq)]
pub enum Tree {
    Leaf,
    Node(Box<[u32]>, String),
    Map {
        keys: Vec<char>,
        values: Option<Vec<Option<u8>>>,
    },
}

/// The fuzzed structure; its type parameters are ε-copy deserialized.
#[derive(Epserde, Debug, Clone, PartialEq)]
pub struct Data<S, B, N, W, A, T> {
    pub shapes: S,
    pub bits: B,
    pub names: N,
    pub shared: W,
    pub words: A,
    pub tight: T,
    pub trees: Vec<Tree>,
    pub boxed: Box<Tree>,
    pub signed: Rc<Vec<Signed>>,
    pub levels: Vec<Level>,
    pub pair: (char, char),
    pub big: u128,
    pub size: usize,
    pub opt: Option<NonZeroU64>,
    pub res: Result<String, [char; 2]>,
    pub bound: Bound<u32>,
    pub flow: ControlFlow<String, char>,
    pub nested: Vec<Vec<NonZeroU16>>,
    pub range: Range<u32>,
    pub inclusive: RangeInclusive<i64>,
}

/// The main fuzzed type.
pub type Owned =
    Data<Vec<Shape>, Vec<bool>, Vec<String>, Arc<Vec<Couple<char>>>, [String; 2], Vec<Tight>>;

/// A zero-copy structure with padding.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
pub struct Padded {
    pub b: bool,
    pub x: u32,
}

/// A packed zero-copy structure with padding.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, packed(2))]
#[epserde(zero_copy)]
pub struct Packed2 {
    pub b: bool,
    pub c: char,
    pub d: bool,
}

/// An over-aligned zero-copy structure, with padding at the end.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, align(16))]
#[epserde(zero_copy)]
pub struct Aligned16 {
    pub c: char,
    pub b: bool,
}

/// A zero-copy enumeration with padding after the tag and after its shorter
/// variants.
#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C, u8)]
#[epserde(zero_copy)]
pub enum Loose {
    Empty,
    Byte(bool),
    Wide(u32, char),
}

/// A structure containing types with padding: its instances are obtained by
/// following a valid header with the input.
#[derive(Epserde, Debug, Clone, PartialEq)]
pub struct Padding<L, P, Q, G> {
    pub loose: L,
    pub padded: P,
    pub packed: Q,
    pub aligned: G,
    pub single: Loose,
    pub inner: Padded,
}

/// The fuzzed type containing types with padding.
pub type PaddedOwned = Padding<Vec<Loose>, Vec<Padded>, Vec<Packed2>, Vec<Aligned16>>;

/// Returns the instance whose serialization is mutated by [`check_input`].
pub fn sample() -> Owned {
    let point = Point {
        x: 7,
        valid: true,
        tag: NonZeroU8::MIN,
        c: 'é',
    };
    Data {
        shapes: vec![
            Shape::Dot(point),
            Shape::Pair(1, 2),
            Shape::Flags([true, false, true, false, false, true, true, false]),
            Shape::Code {
                c: '∑',
                n: NonZeroU32::MAX,
            },
        ],
        bits: vec![true, false, true],
        names: vec!["ε-serde".into(), String::new(), "fuzz".into()],
        shared: Arc::new(vec![Couple { a: 'a', b: 'z' }]),
        words: ["first".into(), "second".into()],
        tight: vec![
            Tight {
                a: 1,
                c: 'π',
                b: true,
            },
            Tight {
                a: 2,
                c: '\u{10FFFF}',
                b: false,
            },
        ],
        trees: vec![
            Tree::Leaf,
            Tree::Node(vec![1, 2, 3].into_boxed_slice(), "node".into()),
            Tree::Map {
                keys: vec!['a', 'b'],
                values: Some(vec![Some(1), None]),
            },
        ],
        boxed: Box::new(Tree::Node(vec![4].into_boxed_slice(), "boxed".into())),
        signed: Rc::new(vec![
            Signed::Minus(1),
            Signed::Five(-5),
            Signed::Big([true, false]),
            Signed::Next(NonZeroU16::MAX),
        ]),
        levels: vec![Level::Low, Level::Mid, Level::High],
        pair: ('x', 'y'),
        big: u128::MAX / 3,
        size: 12345,
        opt: NonZeroU64::new(42),
        res: Err(['o', 'k']),
        bound: Bound::Excluded(9),
        flow: ControlFlow::Break("break".into()),
        nested: vec![vec![NonZeroU16::MIN], vec![]],
        range: 3..5,
        inclusive: -1..=1,
    }
}

/// Serializes `value` with the checked methods.
fn serialize<T: Serialize + Checkable>(value: &T) -> Result<AlignedCursor> {
    let mut cursor = <AlignedCursor>::new();
    value.serialize_checked(&mut cursor)?;
    Ok(cursor)
}

/// Returns the serialization of [`sample`].
pub fn sample_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| match serialize(&sample()) {
        Ok(cursor) => cursor.as_bytes().to_vec(),
        Err(e) => panic!("serialization to memory cannot fail: {e}"),
    })
}

/// Returns a valid header for `T`.
fn header_of<T: SerInner>() -> Vec<u8>
where
    T::SerType: TypeHash + AlignHash,
{
    let mut header = Vec::new();
    if let Err(e) = ser::write_header::<T::SerType>(&mut ser::WriterWithPos::new(&mut header)) {
        panic!("serialization to memory cannot fail: {e}");
    }
    header
}

/// Returns a valid header for [`Owned`].
pub fn header() -> &'static [u8] {
    static HEADER: OnceLock<Vec<u8>> = OnceLock::new();
    HEADER.get_or_init(header_of::<Owned>)
}

/// Returns a valid header for [`PaddedOwned`].
pub fn padded_header() -> &'static [u8] {
    static HEADER: OnceLock<Vec<u8>> = OnceLock::new();
    HEADER.get_or_init(header_of::<PaddedOwned>)
}

/// Returns `bytes` with the given edits applied.
///
/// Each edit is three bytes: a little-endian position, reduced modulo the
/// length of `bytes`, and the byte to write there. A final incomplete edit of
/// one byte truncates `bytes` to the corresponding fraction of its length.
pub fn mutate(bytes: &[u8], edits: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    let mut chunks = edits.chunks_exact(3);
    for edit in &mut chunks {
        let pos = u16::from_le_bytes([edit[0], edit[1]]) as usize % bytes.len();
        bytes[pos] = edit[2];
    }
    if let [fraction] = chunks.remainder() {
        bytes.truncate(bytes.len() * *fraction as usize / 256);
    }
    bytes
}

/// Turns `data` into a serialized instance and checks it.
///
/// The first byte of `data` selects the instance, built from the rest of
/// `data`, modulo four:
///
/// - 0 and 2: the serialization of [`sample`] with the edits of [`mutate`];
/// - 1: a valid header of [`Owned`] followed by the rest of `data`;
/// - 3: a valid header of [`PaddedOwned`] followed by the rest of `data`.
///
/// Returns whether the instance was deserialized successfully, or an error if
/// a check failed (see [`check`] and [`check_padded`]).
pub fn check_input(data: &[u8]) -> Result<bool> {
    match data.split_first() {
        None => check(&[]),
        Some((mode, rest)) => match mode % 4 {
            1 => check(&[header(), rest].concat()),
            3 => check_padded(&[padded_header(), rest].concat()),
            _ => check(&mutate(sample_bytes(), rest)),
        },
    }
}

/// Checks the deserialization of `bytes` as an instance of [`Owned`].
///
/// Besides the checks of [`compare`], if the deserialization succeeds, checks
/// that the serialization of the deserialized value, and that of its ε-copy
/// deserialization, are the same bytes, which are deserialized to the same
/// value.
///
/// Returns whether the deserialization was successful.
pub fn check(bytes: &[u8]) -> Result<bool> {
    let Some(full) = compare::<Owned>(bytes)? else {
        return Ok(false);
    };
    let cursor = serialize(&full)?;
    let again = compare::<Owned>(cursor.as_bytes())?
        .ok_or_else(|| anyhow!("the serialization of a deserialized value is rejected"))?;
    ensure!(
        again == full,
        "the serialization of {full:?} is deserialized to {again:?}"
    );
    let eps = Owned::deserialize_eps_checked(cursor.as_bytes())?;
    ensure!(
        serialize(&eps)?.as_bytes() == cursor.as_bytes(),
        "the serializations of {full:?} and of its ε-copy deserialization differ"
    );
    Ok(true)
}

/// Checks the deserialization of `bytes` as an instance of [`PaddedOwned`]
/// with [`compare`]; if it succeeds, checks that serializing the deserialized
/// value, whose padding bytes come from `bytes`, yields data that does not
/// depend on the padding bytes, and that deserializes to the same value.
///
/// Returns whether the deserialization was successful.
pub fn check_padded(bytes: &[u8]) -> Result<bool> {
    let Some(value) = compare::<PaddedOwned>(bytes)? else {
        return Ok(false);
    };
    let cursor = serialize(&value)?;
    let eps = PaddedOwned::deserialize_eps_checked(cursor.as_bytes())?;
    ensure!(
        eps.loose == value.loose.as_slice()
            && eps.padded == value.padded.as_slice()
            && eps.packed == value.packed.as_slice()
            && eps.aligned == value.aligned.as_slice()
            && eps.single == value.single
            && eps.inner == value.inner,
        "the deserialization of the serialization of {value:?} returned {eps:?}"
    );
    // The same bytes must be obtained from the original data, whose padding is
    // arbitrary, and from the new data, whose padding is zero
    let original = <AlignedCursor>::from_slice(bytes);
    let original = PaddedOwned::deserialize_eps_checked(original.as_bytes())?;
    ensure!(
        serialize(&original)?.as_bytes() == cursor.as_bytes()
            && serialize(&eps)?.as_bytes() == cursor.as_bytes(),
        "the serializations of {value:?} and of its ε-copy deserializations differ"
    );
    Ok(true)
}

/// Deserializes `bytes` by full-copy and ε-copy checked deserialization, and
/// checks that the results agree, comparing their [`Debug`] output, which
/// reads all the deserialized data; if the deserialization succeeds, checks
/// that unchecked full-copy and ε-copy deserialization return the same
/// content.
///
/// Returns the full-copy deserialized value, if the deserialization was
/// successful.
pub fn compare<T>(bytes: &[u8]) -> Result<Option<T>>
where
    T: Deserialize + Checkable + Debug,
    for<'a> DeserType<'a, T>: Debug,
{
    // ε-copy deserialization needs aligned memory
    let cursor = <AlignedCursor>::from_slice(bytes);
    let bytes = cursor.as_bytes();
    let full = T::deserialize_full_checked(&mut &bytes[..]);
    let eps = T::deserialize_eps_checked(bytes);
    let (full, eps) = match (full, eps) {
        (Ok(full), Ok(eps)) => (full, eps),
        (Err(_), Err(_)) => return Ok(None),
        (full, eps) => {
            return Err(anyhow!(
                "full-copy and ε-copy deserialization disagree: {full:?} vs. {eps:?}"
            ));
        }
    };
    let expected = format!("{full:?}");
    ensure!(
        format!("{eps:?}") == expected,
        "ε-copy deserialization returned {eps:?} instead of {expected}"
    );
    // SAFETY: checked deserialization accepted the bytes, so they are a valid
    // serialization of T; if they are not, the undefined behavior is the bug
    // that the sanitizers and Miri look for
    let unchecked = unsafe { T::deserialize_full_unchecked(&mut &bytes[..]) }?;
    ensure!(
        format!("{unchecked:?}") == expected,
        "unchecked full-copy deserialization returned {unchecked:?} instead of {expected}"
    );
    // SAFETY: see above
    let unchecked = unsafe { T::deserialize_eps_unchecked(bytes) }?;
    ensure!(
        format!("{unchecked:?}") == expected,
        "unchecked ε-copy deserialization returned {unchecked:?} instead of {expected}"
    );
    Ok(Some(full))
}
