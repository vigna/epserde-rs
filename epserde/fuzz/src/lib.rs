/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Fuzzing of the checked deserialization methods.
//!
//! The input of [`check_input`] is turned into a serialized instance of
//! [`Owned`], which is then deserialized by both full-copy and ε-copy checked
//! deserialization. Neither must cause undefined behavior or panic, and they
//! must agree: either both fail, or both succeed with the same content.
//!
//! The file is also included by the test `test_checked_mutations` of
//! ε-serde, which runs [`check_input`] on deterministic pseudorandom inputs
//! (also under Miri).

use core::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64};
use core::ops::Range;
use epserde::prelude::*;
use std::sync::OnceLock;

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
pub struct Data<S, B, N> {
    pub shapes: S,
    pub bits: B,
    pub names: N,
    pub trees: Vec<Tree>,
    pub pair: (char, char),
    pub opt: Option<NonZeroU64>,
    pub res: Result<String, [char; 2]>,
    pub nested: Vec<Vec<NonZeroU16>>,
    pub range: Range<u32>,
}

/// The type of the fuzzed instances.
pub type Owned = Data<Vec<Shape>, Vec<bool>, Vec<String>>;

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
        trees: vec![
            Tree::Leaf,
            Tree::Node(vec![1, 2, 3].into_boxed_slice(), "node".into()),
            Tree::Map {
                keys: vec!['a', 'b'],
                values: Some(vec![Some(1), None]),
            },
        ],
        pair: ('x', 'y'),
        opt: NonZeroU64::new(42),
        res: Err(['o', 'k']),
        nested: vec![vec![NonZeroU16::MIN], vec![]],
        range: 3..5,
    }
}

/// Returns the serialization of [`sample`].
pub fn sample_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let mut cursor = <AlignedCursor>::new();
        sample()
            .serialize_checked(&mut cursor)
            .expect("serialization to memory cannot fail");
        cursor.as_bytes().to_vec()
    })
}

/// Returns a valid header for [`Owned`].
pub fn header() -> &'static [u8] {
    static HEADER: OnceLock<Vec<u8>> = OnceLock::new();
    HEADER.get_or_init(|| {
        let mut header = Vec::new();
        ser::write_header::<<Owned as SerInner>::SerType>(&mut ser::WriterWithPos::new(
            &mut header,
        ))
        .expect("serialization to memory cannot fail");
        header
    })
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
/// If the first byte of `data` is even, the rest of `data` is the list of edits
/// of [`mutate`] to apply to [`sample_bytes`]; otherwise, it follows a valid
/// header. Returns whether the instance was deserialized successfully.
pub fn check_input(data: &[u8]) -> bool {
    match data.split_first() {
        None => check(&[]),
        Some((mode, rest)) if mode % 2 == 0 => check(&mutate(sample_bytes(), rest)),
        Some((_, rest)) => check(&[header(), rest].concat()),
    }
}

/// Deserializes `bytes` by full-copy and ε-copy checked deserialization, and
/// checks that the results agree.
///
/// Returns whether the deserialization was successful.
///
/// # Panics
///
/// If the results disagree.
pub fn check(bytes: &[u8]) -> bool {
    // ε-copy deserialization needs aligned memory
    let cursor = <AlignedCursor>::from_slice(bytes);
    let bytes = cursor.as_bytes();
    let full = Owned::deserialize_full_checked(&mut &bytes[..]);
    let eps = Owned::deserialize_eps_checked(bytes);
    match (&full, &eps) {
        (Ok(full), Ok(eps)) => {
            // Formatting reads all the deserialized data
            assert_eq!(format!("{full:?}"), format!("{eps:?}"));
            true
        }
        (Err(_), Err(_)) => false,
        _ => panic!("Full-copy and ε-copy deserialization disagree: {full:?} vs. {eps:?}"),
    }
}
