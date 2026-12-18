/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![cfg(all(feature = "derive", feature = "std"))]

use anyhow::Result;
use core::fmt::Debug;
use core::num::NonZeroU32;
use epserde::deser::Error;
use epserde::impls::iter::SerIter;
use epserde::prelude::*;

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding, no_bit_scan)]
struct Point {
    x: u32,
    y: u32,
}

// Generic zero-copy structures: the absence of padding is checked on each
// instantiation used with a checked method.

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct Counters<const N: usize> {
    absolute: u32,
    relative: [u32; N],
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Pair<A: ZeroCopy, B: ZeroCopy> {
    a: A,
    b: B,
}

// Single values with invalid bit patterns and strings are allowed by
// no_bit_scan
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(checkable, no_bit_scan)]
struct Shape<P> {
    points: P,
    origin: Point,
    name: String,
    closed: bool,
    tags: Vec<Option<char>>,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
enum Item {
    Flag(bool),
    Named { name: String, id: NonZeroU32 },
    Empty,
}

// Zero-copy types with invalid bit patterns

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct WithBool {
    flag: bool,
    value: u8,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Nested(u16, WithBool, [char; 1]);

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
enum ZeroCopyEnum {
    A,
    B,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
enum Discriminants {
    A = 3,
    B = 7,
    C,
}

// Every variant fills the enum, so there is no padding
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum DataEnum {
    A(u8) = 1,
    B(bool),
    C { c: [u8; 1] },
}

// In the discriminants, Self must have its usual meaning, also in the input of
// a macro, where it is just a token
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum SelfDiscriminants {
    A(u8) = stringify!(Self).len() as u8,
    B(bool) = Self::B_TAG,
    C(u8),
}

impl SelfDiscriminants {
    const B_TAG: u8 = 10;
}

// The tag is followed by padding (the payload has alignment four), and C is
// shorter than the enum
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
enum PaddedEnum<T: ZeroCopy> {
    A(u32),
    B(bool, u8, T),
    C,
}

// Static assertions on the implementations of the marker traits

macro_rules! assert_impl {
    ($trait:path: $($ty:ty),* $(,)?) => {$(
        const _: fn() = || {
            fn assert_impl<T: ?Sized + $trait>() {}
            assert_impl::<$ty>();
        };
    )*};
}

assert_impl!(
    Checkable: bool,
    char,
    NonZeroU32,
    Option<bool>,
    Vec<bool>,
    Vec<char>,
    Vec<NonZeroU32>,
    Box<[bool]>,
    Box<[char]>,
    &[NonZeroU32],
    [bool; 4],
    [char; 1],
    (bool, bool),
    Vec<[bool; 2]>,
    Option<Vec<bool>>,
    Result<u32, Box<[char]>>,
    Vec<u32>,
    Box<[f32]>,
    &[u8],
    [u32; 4],
    (u16, u16),
    Vec<Point>,
    String,
    Box<str>,
    &str,
    Vec<String>,
    WithBool,
    Vec<WithBool>,
    Nested,
    ZeroCopyEnum,
    Vec<ZeroCopyEnum>,
    Option<ZeroCopyEnum>,
    Discriminants,
    DataEnum,
    PaddedEnum<u16>,
);

// The derived implementations must bound every field of every variant: the
// type parameter occurs in a single field of the struct, and in the last
// variant of the enum only. The assertions on generic types concern the
// field types not involving parameters.

#[derive(Epserde)]
#[epserde(no_padding, no_bit_scan, no_utf8_scan)]
#[allow(dead_code)]
struct DerivedStruct<T> {
    a: u32,
    #[epserde(force_full_copy)]
    b: Vec<T>,
}

#[derive(Epserde)]
#[epserde(checkable)]
#[allow(dead_code)]
enum DerivedEnum<T> {
    A,
    B(u32),
    C {
        #[epserde(force_full_copy)]
        x: Vec<T>,
    },
}

assert_impl!(
    Checkable: DerivedStruct<u32>,
    DerivedStruct<Option<bool>>,
    DerivedStruct<bool>,
    DerivedEnum<u32>,
    DerivedEnum<Option<char>>,
    DerivedEnum<NonZeroU32>,
    Shape<Vec<Point>>,
    Shape<Vec<bool>>,
    Item,
);

// The assertions are checked also on field types mentioning Self (violations
// are in tests/fail/checked_self_fields.rs)

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding, no_bit_scan)]
struct SelfSized {
    a: [u8; Self::LEN],
    b: u32,
}

impl SelfSized {
    const LEN: usize = 4;
}

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(no_padding, no_bit_scan, no_utf8_scan)]
struct SelfFields {
    a: [Vec<u8>; Self::LEN],
    b: Vec<SelfSized>,
}

impl SelfFields {
    const LEN: usize = 2;
}

// The copy type of the field is bounded only in the generated where clauses
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding, no_bit_scan, bound(deser = "T: ZeroCopy"))]
struct BoundWrapper<T: Copy + 'static> {
    a: T,
}

epserde::assert_no_bit_scan!(Vec<BoundWrapper<u32>>);

// Types containing linear-time validation compile, and are checkable

#[derive(Epserde)]
#[allow(dead_code)]
struct WithFlags {
    flags: Vec<bool>,
    name: String,
}

assert_impl!(Checkable: WithFlags);

// Single values are validated in time bounded by the size of their type, so
// only the elements of sequences count
epserde::assert_no_bit_scan!(
    Point,
    WithBool,
    Nested,
    DataEnum,
    [bool; 4],
    (char, char),
    Vec<u8>,
    Vec<Point>,
    Box<[Counters<3>]>,
    Vec<Option<bool>>,
    Vec<Vec<u8>>,
    Option<Vec<f64>>,
    String,
    Vec<String>,
    Shape<Vec<Point>>,
    DerivedStruct<u32>,
    DerivedStruct<Option<char>>,
    DerivedEnum<Option<bool>>,
    Item,
);

epserde::assert_no_utf8_scan!(
    Point,
    Vec<bool>,
    Vec<char>,
    DataEnum,
    Option<Vec<WithBool>>,
    DerivedStruct<u32>,
    DerivedEnum<char>,
);

// Arrays of length zero contain nothing to validate
epserde::assert_no_bit_scan!(
    Vec<[bool; 0]>,
    Vec<[[char; 3]; 0]>,
    Vec<[[char; 0]; 3]>,
    [Vec<bool>; 0],
    Vec<[Vec<bool>; 0]>,
);
epserde::assert_no_utf8_scan!([String; 0], Vec<[String; 0]>, [[String; 2]; 0]);

const _: () = assert!(!<Vec<[bool; 1]> as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<[Vec<bool>; 1] as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<[String; 1] as Checkable>::NO_UTF8_SCAN);

// A hand-written implementation defining its constants with the macro
// chains the constants of the given types
#[allow(dead_code)]
struct HandWritten(String, Vec<bool>);

#[allow(dead_code)]
struct HandPadded(Vec<Padding>);

unsafe impl Checkable for HandPadded {
    epserde::checkable_constants!(Vec<Padding>);
}

unsafe impl Checkable for HandWritten {
    epserde::checkable_constants!(String, Vec<bool>);
}

const _: () = assert!(!<HandPadded as Checkable>::NO_PADDING);
const _: () = assert!(<HandWritten as Checkable>::NO_PADDING);
const _: () = assert!(!<HandWritten as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<HandWritten as Checkable>::NO_UTF8_SCAN);

// A hand-written implementation for a type whose code relies on no other
// type: with no types, the macro defines constants asserting nothing
#[allow(dead_code)]
struct HandLeaf([u8; 4]);

unsafe impl Checkable for HandLeaf {
    epserde::checkable_constants!();
}

// Hand-written implementations whose own code validates data in linear time
#[allow(dead_code)]
struct HandBits(Vec<u8>);

unsafe impl Checkable for HandBits {
    epserde::checkable_constants!(Vec<u8>; no_bit_scan = false);
}

#[allow(dead_code)]
struct HandUtf8(Vec<u8>);

unsafe impl Checkable for HandUtf8 {
    epserde::checkable_constants!(Vec<u8>; no_utf8_scan = false,);
}

#[allow(dead_code)]
struct HandBoth;

unsafe impl Checkable for HandBoth {
    epserde::checkable_constants!(; no_bit_scan = false, no_utf8_scan = false);
}

// The options can be in any order
#[allow(dead_code)]
struct HandAll;

unsafe impl Checkable for HandAll {
    epserde::checkable_constants!(; no_utf8_scan = false, no_padding = false, no_bit_scan = false);
}

const _: () = assert!(!<HandAll as Checkable>::NO_PADDING);
const _: () = assert!(!<HandAll as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<HandAll as Checkable>::NO_UTF8_SCAN);

const _: () = assert!(!<HandBits as Checkable>::NO_BIT_SCAN);
const _: () = assert!(<HandBits as Checkable>::NO_UTF8_SCAN);
const _: () = assert!(<HandUtf8 as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<HandUtf8 as Checkable>::NO_UTF8_SCAN);
const _: () = assert!(!<HandBoth as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<HandBoth as Checkable>::NO_UTF8_SCAN);
const _: () = assert!(<HandBoth as Checkable>::NO_PADDING);
const _: () = <HandBoth as Checkable>::ASSERTIONS;

const _: () = assert!(<HandLeaf as Checkable>::NO_PADDING);
const _: () = <HandLeaf as Checkable>::ASSERTIONS;
const _: () = assert!(<HandLeaf as Checkable>::NO_BIT_SCAN);
const _: () = assert!(<HandLeaf as Checkable>::NO_UTF8_SCAN);
const _: () = assert!(<Vec<Option<bool>> as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<Vec<WithBool> as Checkable>::NO_BIT_SCAN);
const _: () = assert!(<Vec<Point> as Checkable>::NO_BIT_SCAN);

// A structure with padding can be used with all checked methods, but the
// constant NO_PADDING of the types containing it is false

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
#[allow(dead_code)]
struct Padding {
    a: u8,
    b: u32,
}

assert_impl!(Checkable: Padding);

const _: () = assert!(!<Padding as Checkable>::NO_PADDING);
const _: () = assert!(!<Vec<Option<Padding>> as Checkable>::NO_PADDING);
const _: () = assert!(!<Pair<u32, Pair<u8, u32>> as Checkable>::NO_PADDING);
const _: () = assert!(!<PaddedEnum<u16> as Checkable>::NO_PADDING);
const _: () = assert!(<[Padding; 0] as Checkable>::NO_PADDING);

epserde::assert_no_padding!(
    Point,
    Counters<0>,
    Counters<3>,
    Pair<u8, u8>,
    Vec<Pair<u32, f32>>,
    Shape<Vec<Point>>,
    Shape<Box<[Counters<2>]>>,
    Item,
    (Pair<u16, u16>, Pair<u16, u16>),
    Never,
    Vec<Never>,
    Vec<bool>,
    WithBool,
    Nested,
    ZeroCopyEnum,
    Discriminants,
    DataEnum,
    Vec<DataEnum>,
);

// An enum without variants is checkable: deserialization always fails
#[derive(Epserde, Debug)]
enum Never {}

/// Serializes a value with the checked API into an aligned cursor.
fn ser<T: Serialize + Checkable>(value: &T) -> Result<AlignedCursor> {
    let mut cursor = <AlignedCursor>::new();
    value.serialize_checked(&mut cursor)?;
    Ok(cursor)
}

/// Fully deserializes from (a copy of) the bytes with the checked API.
fn full<T: Deserialize + Checkable>(bytes: &[u8]) -> Result<T, Error> {
    let mut reader = std::io::Cursor::new(bytes);
    T::deserialize_full_checked(&mut reader)
}

/// Returns the bytes of the cursor with the last `n` bytes replaced by
/// `tail`, in an aligned cursor.
fn corrupt_tail(cursor: &AlignedCursor, tail: &[u8]) -> AlignedCursor {
    let mut corrupted = <AlignedCursor>::new();
    let bytes = cursor.as_bytes();
    std::io::Write::write_all(&mut corrupted, bytes).unwrap();
    let len = bytes.len();
    corrupted.as_bytes_mut()[len - tail.len()..].copy_from_slice(tail);
    corrupted
}

fn round_trip_full<T: Serialize + Deserialize + Checkable + PartialEq + Debug>(
    value: T,
) -> Result<()> {
    let cursor = ser(&value)?;
    assert_eq!(full::<T>(cursor.as_bytes())?, value);
    Ok(())
}

#[test]
fn test_round_trip_primitives() -> Result<()> {
    round_trip_full(42_u64)?;
    round_trip_full(-3.5_f64)?;
    round_trip_full(true)?;
    round_trip_full('ε')?;
    round_trip_full(NonZeroU32::new(7).unwrap())?;
    round_trip_full(Some(false))?;
    round_trip_full((1_u16, 2_u16, 3_u16))?;
    round_trip_full([1_u8, 2, 3])?;
    round_trip_full("ε-serde".to_string())?;
    round_trip_full(Box::<str>::from("checked"))?;
    round_trip_full(vec![1_u32, 2, 3])?;
    round_trip_full(vec![Some('a'), None])?;
    round_trip_full(vec![[1_u16, 2]].into_boxed_slice())?;
    round_trip_full(Ok::<_, bool>(3_i8))?;
    round_trip_full(0_usize..10)?;
    Ok(())
}

#[test]
fn test_round_trip_eps() -> Result<()> {
    let v = vec![1_u32, 2, 3];
    let cursor = ser(&v)?;
    let eps: &[u32] = <Vec<u32>>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(eps, v.as_slice());

    let s = "ε-serde".to_string();
    let cursor = ser(&s)?;
    assert_eq!(String::deserialize_eps_checked(cursor.as_bytes())?, s);

    let b = true;
    let cursor = ser(&b)?;
    assert!(bool::deserialize_eps_checked(cursor.as_bytes())?);
    Ok(())
}

#[test]
fn test_derived() -> Result<()> {
    let shape = Shape {
        points: vec![Point { x: 0, y: 1 }, Point { x: 2, y: 3 }],
        origin: Point { x: 5, y: 6 },
        name: "shape".to_string(),
        closed: true,
        tags: vec![Some('x'), None],
    };
    let cursor = ser(&shape)?;
    assert_eq!(full::<Shape<Vec<Point>>>(cursor.as_bytes())?, shape);
    let eps = <Shape<Vec<Point>>>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(eps.points, shape.points.as_slice());
    assert_eq!(eps.origin, shape.origin);
    assert_eq!(eps.name, shape.name);
    assert_eq!(eps.closed, shape.closed);
    assert_eq!(eps.tags, shape.tags);

    let items = vec![
        Item::Flag(true),
        Item::Named {
            name: "n".to_string(),
            id: NonZeroU32::new(1).unwrap(),
        },
        Item::Empty,
    ];
    round_trip_full(items.clone())?;
    let cursor = ser(&items)?;
    assert_eq!(
        <Vec<Item>>::deserialize_eps_checked(cursor.as_bytes())?,
        items
    );
    Ok(())
}

#[test]
fn test_generic_zero_copy() -> Result<()> {
    let counters = vec![
        Counters {
            absolute: 1,
            relative: [2, 3, 4],
        },
        Counters {
            absolute: 5,
            relative: [6, 7, 8],
        },
    ];
    round_trip_full(counters.clone())?;
    let cursor = ser(&counters)?;
    assert_eq!(
        <Vec<Counters<3>>>::deserialize_eps_checked(cursor.as_bytes())?,
        counters.as_slice()
    );

    let shape = Shape {
        points: vec![Pair { a: 1_u16, b: 2_u16 }, Pair { a: 3, b: 4 }].into_boxed_slice(),
        origin: Point { x: 0, y: 0 },
        name: "pairs".to_string(),
        closed: false,
        tags: vec![],
    };
    round_trip_full(shape.clone())?;
    let cursor = ser(&shape)?;
    let eps = <Shape<Box<[Pair<u16, u16>]>>>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(eps.points, &*shape.points);

    round_trip_full(Pair {
        a: [1_u8; 4],
        b: 2_u32,
    })?;
    Ok(())
}

#[test]
fn test_self_fields() -> Result<()> {
    let b = vec![SelfSized { a: [1; 4], b: 2 }];
    round_trip_full(SelfFields {
        a: [vec![1, 2], vec![3]],
        b,
    })
}

#[test]
fn test_empty_arrays() -> Result<()> {
    round_trip_full(vec![[true; 0]; 3])?;
    let a: [String; 0] = [];
    round_trip_full(a)?;
    let v: Vec<[Vec<bool>; 0]> = vec![[], [], []];
    let cursor = ser(&v)?;
    let eps: Vec<[&[bool]; 0]> = <Vec<[Vec<bool>; 0]>>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(eps.len(), 3);
    Ok(())
}

#[test]
fn test_bound_wrapper() -> Result<()> {
    round_trip_full(vec![BoundWrapper { a: 1_u32 }])
}

#[test]
fn test_compatible_with_unchecked() -> Result<()> {
    // Data serialized with the unchecked API can be read by the checked one,
    // and vice versa.
    let v = vec!["a".to_string(), "b".to_string()];
    let mut cursor = <AlignedCursor>::new();
    unsafe { v.serialize_unchecked(&mut cursor)? };
    assert_eq!(full::<Vec<String>>(cursor.as_bytes())?, v);

    let cursor = ser(&v)?;
    let w = unsafe { <Vec<String>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(w, v);
    Ok(())
}

#[test]
fn test_schema() -> Result<()> {
    let shape = Shape {
        points: vec![Point { x: 1, y: 2 }, Point { x: 3, y: 4 }],
        origin: Point { x: 5, y: 6 },
        name: "shape".to_string(),
        closed: true,
        tags: vec![Some('a'), None],
    };
    let mut cursor = <AlignedCursor>::new();
    let schema = shape.serialize_with_schema_checked(&mut cursor)?;
    // Generating the schema does not change the data
    assert_eq!(cursor.as_bytes(), ser(&shape)?.as_bytes());

    // The schema is the same returned by the unchecked method
    let mut unchecked_cursor = <AlignedCursor>::new();
    // SAFETY: the type has a derived implementation
    let unchecked = unsafe { shape.serialize_with_schema_unchecked(&mut unchecked_cursor)? };
    assert_eq!(schema.to_csv(), unchecked.to_csv());

    // The rows locate the data
    let row = |field: &str| {
        let row = schema.0.iter().find(|row| row.field == field);
        row.map(|row| &cursor.as_bytes()[row.offset..row.offset + row.size])
    };
    let mut points = Vec::new();
    for value in 1_u32..=4 {
        points.extend_from_slice(&value.to_ne_bytes());
    }
    assert_eq!(row("ROOT.points.zero"), Some(&points[..]));
    assert_eq!(row("ROOT.name.zero"), Some(&b"shape"[..]));
    assert_eq!(row("ROOT.closed"), Some(&[1][..]));
    assert_eq!(row("ROOT.missing"), None);
    Ok(())
}

#[test]
fn test_invalid_bool() -> Result<()> {
    let cursor = corrupt_tail(&ser(&true)?, &[2]);
    assert!(matches!(
        full::<bool>(cursor.as_bytes()),
        Err(Error::InvalidValue("bool"))
    ));
    assert!(matches!(
        bool::deserialize_eps_checked(cursor.as_bytes()),
        Err(Error::InvalidValue("bool"))
    ));
    Ok(())
}

#[test]
fn test_invalid_char() -> Result<()> {
    for invalid in [0xD800_u32, 0x110000] {
        let cursor = corrupt_tail(&ser(&'a')?, &invalid.to_ne_bytes());
        assert!(matches!(
            full::<char>(cursor.as_bytes()),
            Err(Error::InvalidValue("char"))
        ));
        assert!(matches!(
            char::deserialize_eps_checked(cursor.as_bytes()),
            Err(Error::InvalidValue("char"))
        ));
    }
    Ok(())
}

#[test]
fn test_invalid_nonzero() -> Result<()> {
    let cursor = corrupt_tail(&ser(&NonZeroU32::new(1).unwrap())?, &0_u32.to_ne_bytes());
    assert!(matches!(
        full::<NonZeroU32>(cursor.as_bytes()),
        Err(Error::InvalidValue("NonZeroU32"))
    ));
    assert!(matches!(
        NonZeroU32::deserialize_eps_checked(cursor.as_bytes()),
        Err(Error::InvalidValue("NonZeroU32"))
    ));
    Ok(())
}

#[test]
fn test_invalid_utf8() -> Result<()> {
    let cursor = corrupt_tail(&ser(&"ab".to_string())?, &[0xFF]);
    assert!(matches!(
        full::<String>(cursor.as_bytes()),
        Err(Error::InvalidUtf8(_))
    ));
    assert!(matches!(
        String::deserialize_eps_checked(cursor.as_bytes()),
        Err(Error::InvalidUtf8(_))
    ));
    assert!(matches!(
        full::<Box<str>>(cursor.as_bytes()),
        Err(Error::InvalidUtf8(_))
    ));
    Ok(())
}

#[test]
fn test_invalid_in_derived() -> Result<()> {
    // The last byte of the serialization of Item::Flag(true) is the bool
    let cursor = corrupt_tail(&ser(&Item::Flag(true))?, &[3]);
    assert!(matches!(
        full::<Item>(cursor.as_bytes()),
        Err(Error::InvalidValue("bool"))
    ));
    assert!(matches!(
        Item::deserialize_eps_checked(cursor.as_bytes()),
        Err(Error::InvalidValue("bool"))
    ));
    Ok(())
}

/// Overwrites every byte of the serialization of a structure with several
/// values, checking that checked deserialization never misbehaves (this test
/// is meaningful mainly under Miri).
#[test]
fn test_corruption_sweep() -> Result<()> {
    let shape = Shape {
        points: vec![Point { x: 0, y: 1 }],
        origin: Point { x: 5, y: 6 },
        name: "sé".to_string(),
        closed: true,
        tags: vec![Some('x'), None],
    };
    let items = vec![
        Item::Flag(true),
        Item::Named {
            name: "n".to_string(),
            id: NonZeroU32::new(1).unwrap(),
        },
    ];
    let shape_cursor = ser(&shape)?;
    let items_cursor = ser(&items)?;
    let values: &[u8] = if cfg!(miri) {
        &[0x00, 0xFF]
    } else {
        &[0x00, 0x01, 0x02, 0x7F, 0x80, 0xC3, 0xFF]
    };
    for cursor in [&shape_cursor, &items_cursor] {
        let len = cursor.as_bytes().len();
        for pos in 0..len {
            for &value in values {
                let mut corrupted = <AlignedCursor>::new();
                std::io::Write::write_all(&mut corrupted, cursor.as_bytes())?;
                corrupted.as_bytes_mut()[pos] = value;
                let bytes = corrupted.as_bytes();
                if core::ptr::eq(cursor, &shape_cursor) {
                    let _ = full::<Shape<Vec<Point>>>(bytes);
                    let _ = <Shape<Vec<Point>>>::deserialize_eps_checked(bytes);
                } else {
                    let _ = full::<Vec<Item>>(bytes);
                    let _ = <Vec<Item>>::deserialize_eps_checked(bytes);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn test_mem_case() -> Result<()> {
    let v = vec!["a".to_string(), "bc".to_string()];
    let cursor = ser(&v)?;
    let bytes = cursor.as_bytes();
    let mem_case = <Vec<String>>::read_mem_checked(bytes, bytes.len())?;
    assert_eq!(*mem_case.uncase(), v);
    #[cfg(feature = "mmap")]
    {
        let mmap_case = <Vec<String>>::read_mmap_checked(bytes, bytes.len(), Flags::empty())?;
        assert_eq!(*mmap_case.uncase(), v);
    }
    Ok(())
}

// All proper prefixes of a serialized value must be rejected: in particular, the
// zeros following the data in the memory allocated by the loading methods must
// not be read as part of the data.
fn assert_truncated<T: Serialize + Deserialize + Checkable>(value: &T) -> Result<()> {
    let cursor = ser(value)?;
    let bytes = cursor.as_bytes();
    let dir = std::env::temp_dir().join(format!("epserde_test_truncated_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("data");
    for len in 0..bytes.len() {
        let prefix = &bytes[..len];
        assert!(T::deserialize_full_checked(&mut &*prefix).is_err());
        assert!(T::deserialize_eps_checked(prefix).is_err());
        assert!(T::read_mem_checked(prefix, len).is_err());
        #[cfg(feature = "mmap")]
        assert!(T::read_mmap_checked(prefix, len, Flags::empty()).is_err());
        // Files are slower, so we test just the last few prefixes
        if len + 20 > bytes.len() {
            std::fs::write(&path, prefix)?;
            assert!(T::load_full_checked(&path).is_err());
            assert!(T::load_mem_checked(&path).is_err());
            #[cfg(feature = "mmap")]
            {
                assert!(T::load_mmap_checked(&path, Flags::empty()).is_err());
                assert!(unsafe { T::mmap_checked(&path, Flags::empty()) }.is_err());
            }
        }
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "slow, and mmap_checked is not supported")]
fn test_truncated() -> Result<()> {
    assert_truncated(&u64::MAX)?;
    assert_truncated(&vec![7_u8; 100])?;
    assert_truncated(&vec!["a".to_string(), "bc".to_string()])?;
    // The data is stored at an offset inside the allocated memory
    assert_truncated(&vec![Aligned128([1; 128]), Aligned128([2; 128])])
}

#[test]
fn test_files() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("epserde_test_checked_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("data");
    let v = vec![1_u64, 2, 3];
    v.store_checked(&path)?;
    assert_eq!(<Vec<u64>>::load_full_checked(&path)?, v);
    assert_eq!(*<Vec<u64>>::load_mem_checked(&path)?.uncase(), v.as_slice());
    #[cfg(feature = "mmap")]
    {
        assert_eq!(
            *<Vec<u64>>::load_mmap_checked(&path, Flags::empty())?.uncase(),
            v.as_slice()
        );
        let mmap_case = unsafe { <Vec<u64>>::mmap_checked(&path, Flags::empty())? };
        assert_eq!(*mmap_case.uncase(), v.as_slice());
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, align(128))]
#[epserde(zero_copy)]
struct Aligned128([u8; 128]);

// Types containing a structure with padding can be used with all methods (see
// also test_padding.rs)

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padded {
    a: u8,
    b: u32,
}

#[derive(Epserde, Debug, PartialEq)]
struct DeepWithPadded {
    v: Vec<Padded>,
}

#[derive(Epserde, Debug, PartialEq)]
struct GenericWithPadded<T> {
    v: Vec<Padded>,
    t: T,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct ZeroCopyWithPadded {
    p: Padded,
    x: u64,
}

#[test]
fn test_padded_fields() -> Result<()> {
    let p = Padded { a: 1, b: 2 };

    let d = DeepWithPadded { v: vec![p, p] };
    let mut cursor = <AlignedCursor>::new();
    unsafe { d.serialize_unchecked(&mut cursor)? };
    let e = unsafe { <DeepWithPadded>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(e.v, d.v.as_slice());

    let g = GenericWithPadded {
        v: vec![p],
        t: 3_u32,
    };
    let mut cursor = <AlignedCursor>::new();
    unsafe { g.serialize_unchecked(&mut cursor)? };
    let f =
        unsafe { <GenericWithPadded<u32>>::deserialize_full_unchecked(&mut cursor.as_bytes())? };
    assert_eq!(f, g);

    let z = [ZeroCopyWithPadded { p, x: 4 }];
    let mut cursor = <AlignedCursor>::new();
    unsafe { z.serialize_unchecked(&mut cursor)? };
    let e = unsafe { <[ZeroCopyWithPadded; 1]>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(*e, z);
    let e = <[ZeroCopyWithPadded; 1]>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(*e, z);
    let f = <[ZeroCopyWithPadded; 1]>::deserialize_full_checked(&mut cursor.as_bytes())?;
    assert_eq!(f, z);

    let cursor = ser(&d)?;
    let e = <DeepWithPadded>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(e.v, d.v.as_slice());
    let f = <DeepWithPadded>::deserialize_full_checked(&mut cursor.as_bytes())?;
    assert_eq!(f, d);
    Ok(())
}

/// A reader that reads the buffer it receives before filling it.
struct BufferReadingReader<'a> {
    data: &'a [u8],
    sum: u64,
}

impl std::io::Read for BufferReadingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        for &b in buf.iter() {
            self.sum = self.sum.wrapping_add(b as u64);
        }
        let n = buf.len().min(self.data.len());
        buf[..n].copy_from_slice(&self.data[..n]);
        self.data = &self.data[n..];
        Ok(n)
    }
}

/// In checked mode a reader never receives uninitialized memory, not even in
/// the padding of a zero-copy value: Miri detects a violation.
#[test]
fn test_padded_value_initialized_for_reader() -> Result<()> {
    let p = Padded { a: 1, b: 2 };
    let cursor = ser(&p)?;
    let mut reader = BufferReadingReader {
        data: cursor.as_bytes(),
        sum: 0,
    };
    assert_eq!(<Padded>::deserialize_full_checked(&mut reader)?, p);

    let a = [p, p];
    let cursor = ser(&a)?;
    let mut reader = BufferReadingReader {
        data: cursor.as_bytes(),
        sum: 0,
    };
    assert_eq!(<[Padded; 2]>::deserialize_full_checked(&mut reader)?, a);
    Ok(())
}

#[test]
fn test_padded_arbitrary_padding() -> Result<()> {
    let v = vec![Padded { a: 1, b: 2 }, Padded { a: 3, b: 4 }];
    let cursor = ser(&v)?;
    // The two elements are the last 16 bytes: fill them, padding included,
    // with arbitrary values
    let mut bytes = cursor.as_bytes().to_vec();
    let len = bytes.len();
    bytes[len - 16..].fill(0xAB);
    let cursor = <AlignedCursor>::from_slice(&bytes);
    let e = <Vec<Padded>>::deserialize_eps_checked(cursor.as_bytes())?;
    let p = Padded {
        a: 0xAB,
        b: 0xABABABAB,
    };
    assert_eq!(e, [p, p]);
    let f = <Vec<Padded>>::deserialize_full_checked(&mut bytes.as_slice())?;
    assert_eq!(f, [p, p]);
    Ok(())
}

#[derive(Epserde, Debug)]
struct MaybeNever {
    o: Option<Never>,
}

#[test]
fn test_empty_enum() -> Result<()> {
    let mut cursor = <AlignedCursor>::new();
    MaybeNever { o: None }.serialize_checked(&mut cursor)?;
    let mut bytes = cursor.as_bytes().to_vec();
    // Turn None into Some, and append the tag of the empty enum
    *bytes.last_mut().unwrap() = 1;
    let len = bytes.len();
    for tag in [0_usize, 1, usize::MAX] {
        bytes.truncate(len);
        bytes.extend_from_slice(&tag.to_ne_bytes());
        let mut aligned = <AlignedCursor>::new();
        epserde::ser::WriteNoStd::write_all(&mut aligned, &bytes)?;
        assert!(matches!(
            <MaybeNever>::deserialize_full_checked(&mut aligned.as_bytes()),
            Err(Error::InvalidTag(t)) if t == tag
        ));
        assert!(matches!(
            <MaybeNever>::deserialize_eps_checked(aligned.as_bytes()),
            Err(Error::InvalidTag(t)) if t == tag
        ));
    }
    Ok(())
}

// The deserialization types of checkable types are checkable, too, so ε-copy
// deserialized values can be serialized again with the checked methods,
// yielding the same bytes

#[derive(Epserde, Debug, PartialEq)]
struct Reser<P> {
    points: P,
    name: String,
    closed: bool,
    range: core::ops::Range<usize>,
    label: Option<Box<str>>,
}

#[derive(Epserde, Debug, PartialEq)]
enum ReserEnum<T> {
    A(T),
    B { s: String },
    C,
}

fn reser<T: Serialize + Deserialize + Checkable>(value: &T) -> Result<()>
where
    for<'a> DeserType<'a, T>: Serialize + Checkable,
{
    let cursor = ser(value)?;
    let eps = T::deserialize_eps_checked(cursor.as_bytes())?;
    let again = ser(&eps)?;
    assert_eq!(again.as_bytes(), cursor.as_bytes());
    Ok(())
}

#[test]
fn test_reserialize_eps() -> Result<()> {
    let p = Point { x: 1, y: 2 };
    reser(&Reser {
        points: vec![p, p],
        name: "a".to_string(),
        closed: true,
        range: 0..3,
        label: Some("x".into()),
    })?;
    reser(&Reser {
        points: [p; 2],
        name: "b".to_string(),
        closed: false,
        range: 1..2,
        label: None,
    })?;
    reser(&Reser {
        points: vec!["c".to_string()].into_boxed_slice(),
        name: "c".to_string(),
        closed: false,
        range: 2..2,
        label: None,
    })?;
    reser(&vec![
        ReserEnum::A(vec![1_u8]),
        ReserEnum::B { s: "q".into() },
        ReserEnum::C,
    ])?;
    reser(&(p, p))?;
    reser(&Some(vec![vec![1_u64]]))?;
    reser(&Box::new(7_u32))?;
    reser(&std::rc::Rc::new([1_u16; 3]))?;
    reser(&Ok::<char, Option<bool>>('x'))?;
    reser(&NonZeroU32::new(5))?;
    Ok(())
}

// Validation of zero-copy data with invalid bit patterns

/// Asserts that full-copy and ε-copy checked deserialization of the bytes of
/// the cursor fail with an invalid value.
fn assert_invalid<T: Deserialize + Checkable>(cursor: &AlignedCursor) {
    assert!(matches!(
        full::<T>(cursor.as_bytes()),
        Err(Error::InvalidValue(_))
    ));
    assert!(matches!(
        T::deserialize_eps_checked(cursor.as_bytes()),
        Err(Error::InvalidValue(_))
    ));
}

/// Returns the full-copy and ε-copy checked deserializations of the bytes of
/// the cursor with the last bytes replaced by `tail`, checking that the
/// ε-copy deserialization succeeds whenever the full-copy one does.
fn with_tail<T: Deserialize + Checkable>(cursor: &AlignedCursor, tail: &[u8]) -> Result<T, Error> {
    let corrupted = corrupt_tail(cursor, tail);
    let res = full::<T>(corrupted.as_bytes());
    assert_eq!(
        T::deserialize_eps_checked(corrupted.as_bytes()).is_ok(),
        res.is_ok()
    );
    res
}

#[test]
fn test_validated_sequences() -> Result<()> {
    let v = vec![true, false, true];
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    assert_eq!(
        <Vec<bool>>::deserialize_eps_checked(cursor.as_bytes())?,
        v.as_slice()
    );
    assert_invalid::<Vec<bool>>(&corrupt_tail(&cursor, &[2]));

    let v = vec!['a', 'ε'];
    round_trip_full(v.clone())?;
    for invalid in [0xD800_u32, 0x110000] {
        assert_invalid::<Vec<char>>(&corrupt_tail(&ser(&v)?, &invalid.to_ne_bytes()));
    }

    let v = vec![NonZeroU32::new(1).unwrap(); 3].into_boxed_slice();
    round_trip_full(v.clone())?;
    assert_invalid::<Box<[NonZeroU32]>>(&corrupt_tail(&ser(&v)?, &0_u32.to_ne_bytes()));

    let a = [true, false, true];
    round_trip_full(a)?;
    assert_invalid::<[bool; 3]>(&corrupt_tail(&ser(&a)?, &[2]));

    let t = (false, true, true);
    round_trip_full(t)?;
    assert_invalid::<(bool, bool, bool)>(&corrupt_tail(&ser(&t)?, &[0xFF]));

    // The elements of a sequence of tuples are validated by the tuple's
    // is_valid_bits, without calling its deserialization methods
    let v = vec![(true, false), (false, true)];
    round_trip_full(v.clone())?;
    assert_invalid::<Vec<(bool, bool)>>(&corrupt_tail(&ser(&v)?, &[2]));

    // A deep-copy array is validated element by element
    let a = [vec![true], vec![false]];
    round_trip_full(a.clone())?;
    assert_invalid::<[Vec<bool>; 2]>(&corrupt_tail(&ser(&a)?, &[2]));
    Ok(())
}

#[test]
fn test_validated_structures() -> Result<()> {
    let w = WithBool {
        flag: true,
        value: 3,
    };
    round_trip_full(w)?;
    round_trip_full(vec![w, w])?;
    let cursor = ser(&vec![w, w])?;
    assert_eq!(
        <Vec<WithBool>>::deserialize_eps_checked(cursor.as_bytes())?,
        [w, w]
    );
    // The last two bytes are the flag and the value of the last element
    assert_eq!(
        with_tail::<Vec<WithBool>>(&cursor, &[0, 0xFF])?,
        [
            w,
            WithBool {
                flag: false,
                value: 0xFF
            }
        ]
    );
    assert_invalid::<Vec<WithBool>>(&corrupt_tail(&cursor, &[2, 0]));
    assert_invalid::<WithBool>(&corrupt_tail(&ser(&w)?, &[2, 0]));

    let n = Nested(1, w, ['x']);
    round_trip_full(vec![n, n])?;
    let cursor = ser(&vec![n, n])?;
    assert_invalid::<Vec<Nested>>(&corrupt_tail(&cursor, &0xDFFF_u32.to_ne_bytes()));
    // The flag of the inner structure of the last element
    let mut tail = [2_u8, 0, 0, 0, 0, 0];
    tail[2..].copy_from_slice(&('x' as u32).to_ne_bytes());
    assert_invalid::<Vec<Nested>>(&corrupt_tail(&cursor, &tail));
    tail[0] = 1;
    assert!(with_tail::<Vec<Nested>>(&cursor, &tail).is_ok());
    Ok(())
}

#[test]
fn test_validated_enums() -> Result<()> {
    let v = vec![ZeroCopyEnum::A, ZeroCopyEnum::B];
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    let size = size_of::<ZeroCopyEnum>();
    let tag = |t: u32| t.to_ne_bytes()[..size].to_vec();
    assert_eq!(
        with_tail::<Vec<ZeroCopyEnum>>(&cursor, &tag(0))?,
        [ZeroCopyEnum::A, ZeroCopyEnum::A]
    );
    assert_invalid::<Vec<ZeroCopyEnum>>(&corrupt_tail(&cursor, &tag(2)));
    assert_invalid::<ZeroCopyEnum>(&corrupt_tail(&ser(&ZeroCopyEnum::B)?, &tag(2)));

    let v = vec![Discriminants::A, Discriminants::B, Discriminants::C];
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    for (t, d) in [
        (3, Discriminants::A),
        (7, Discriminants::B),
        (8, Discriminants::C),
    ] {
        assert_eq!(with_tail::<Vec<Discriminants>>(&cursor, &tag(t))?[2], d);
    }
    for t in [0, 1, 4, 9, u32::MAX] {
        assert_invalid::<Vec<Discriminants>>(&corrupt_tail(&cursor, &tag(t)));
    }

    let v = vec![DataEnum::A(1), DataEnum::B(true), DataEnum::C { c: [2] }];
    assert_eq!(size_of::<DataEnum>(), 2);
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    assert_eq!(
        <Vec<DataEnum>>::deserialize_eps_checked(cursor.as_bytes())?,
        v.as_slice()
    );
    for (tail, d) in [
        ([1, 0xFF], DataEnum::A(0xFF)),
        ([2, 0], DataEnum::B(false)),
        ([3, 0xFF], DataEnum::C { c: [0xFF] }),
    ] {
        assert_eq!(with_tail::<Vec<DataEnum>>(&cursor, &tail)?[2], d);
    }
    for tail in [[2, 2], [0, 0], [4, 0], [0xFF, 1]] {
        assert_invalid::<Vec<DataEnum>>(&corrupt_tail(&cursor, &tail));
    }
    Ok(())
}

#[test]
fn test_validated_self_discriminants() -> Result<()> {
    let v = vec![
        SelfDiscriminants::A(1),
        SelfDiscriminants::B(true),
        SelfDiscriminants::C(2),
    ];
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    assert_eq!(
        <Vec<SelfDiscriminants>>::deserialize_eps_checked(cursor.as_bytes())?,
        v.as_slice()
    );
    for (tail, d) in [
        ([4, 0xFF], SelfDiscriminants::A(0xFF)),
        ([10, 0], SelfDiscriminants::B(false)),
        ([11, 3], SelfDiscriminants::C(3)),
    ] {
        assert_eq!(with_tail::<Vec<SelfDiscriminants>>(&cursor, &tail)?[2], d);
    }
    // The second tag is the length of the name of the type
    for tail in [[10, 2], [17, 0], [12, 0]] {
        assert_invalid::<Vec<SelfDiscriminants>>(&corrupt_tail(&cursor, &tail));
    }
    Ok(())
}

// In a generic enum a discriminant can contain the token Self only if it does not
// denote the enum (e.g., in the input of a macro)
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum GenericSelfDiscriminants<const N: usize> {
    A([bool; N]) = 2 * stringify!(Self).len() as u8,
    B([u8; N]),
}

#[test]
fn test_validated_generic_self_discriminants() -> Result<()> {
    type E = GenericSelfDiscriminants<1>;
    let v = vec![E::A([true]), E::B([2])];
    round_trip_full(v.clone())?;
    let cursor = ser(&v)?;
    assert_eq!(
        <Vec<E>>::deserialize_eps_checked(cursor.as_bytes())?,
        v.as_slice()
    );
    assert_eq!(with_tail::<Vec<E>>(&cursor, &[8, 0])?[1], E::A([false]));
    for tail in [[8, 2], [7, 0], [10, 0]] {
        assert_invalid::<Vec<E>>(&corrupt_tail(&cursor, &tail));
    }
    Ok(())
}

// The messages of the assertions contain the types of the fields, whose braces
// must not be interpreted as format specifiers
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(no_padding, no_bit_scan, no_utf8_scan)]
struct BracesInFields {
    a: [u8; {
        let n = 2;
        n + 1
    }],
    b: Vec<
        [u16; {
            let n = 2;
            n * 2
        }],
    >,
}

#[test]
fn test_braces_in_fields() -> Result<()> {
    round_trip_full(BracesInFields {
        a: [1, 2, 3],
        b: vec![[1, 2, 3, 4]],
    })
}

#[test]
fn test_validated_padded_enum() -> Result<()> {
    // Tag, padding to the alignment of u32, then the fields
    assert_eq!(
        size_of::<PaddedEnum<u16>>(),
        2 * size_of::<u32>().max(size_of::<ZeroCopyEnum>())
    );
    let v = vec![PaddedEnum::A(1), PaddedEnum::B(true, 2, 3), PaddedEnum::C];
    let cursor = ser(&v)?;
    let f = <Vec<PaddedEnum<u16>>>::deserialize_full_checked(&mut cursor.as_bytes())?;
    assert_eq!(f, v);
    let e = <Vec<PaddedEnum<u16>>>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(e, v.as_slice());

    let size = size_of::<PaddedEnum<u16>>();
    let tag_size = size_of::<ZeroCopyEnum>();
    let element = |tag: u32, payload: [u8; 4]| {
        let mut bytes = vec![0xAB; size];
        bytes[..tag_size].copy_from_slice(&tag.to_ne_bytes()[..tag_size]);
        bytes[size - 4..].copy_from_slice(&payload);
        bytes
    };
    let b = |flag: u8| {
        let mut payload = [flag, 5, 0, 0];
        payload[2..].copy_from_slice(&6_u16.to_ne_bytes());
        payload
    };
    assert_eq!(
        with_tail::<Vec<PaddedEnum<u16>>>(&cursor, &element(0, [0xFF; 4]))?[2],
        PaddedEnum::A(u32::MAX)
    );
    assert_eq!(
        with_tail::<Vec<PaddedEnum<u16>>>(&cursor, &element(1, b(0)))?[2],
        PaddedEnum::B(false, 5, 6)
    );
    // The payload of C is padding, and accepts every value
    assert_eq!(
        with_tail::<Vec<PaddedEnum<u16>>>(&cursor, &element(2, [0xFF; 4]))?[2],
        PaddedEnum::C
    );
    assert_invalid::<Vec<PaddedEnum<u16>>>(&corrupt_tail(&cursor, &element(1, b(2))));
    assert_invalid::<Vec<PaddedEnum<u16>>>(&corrupt_tail(&cursor, &element(3, b(0))));
    Ok(())
}

#[test]
fn test_validation_across_chunks() -> Result<()> {
    // Full-copy checked deserialization reads vectors in chunks of 64 KiB
    let len = 3 * (1 << 16) + 5;
    let v = vec![true; len];
    let cursor = ser(&v)?;
    assert_eq!(full::<Vec<bool>>(cursor.as_bytes())?, v);
    let total = cursor.as_bytes().len();
    for index in [0, (1 << 16) - 1, 1 << 16, 2 * (1 << 16) + 7, len - 1] {
        let mut corrupted = <AlignedCursor>::new();
        std::io::Write::write_all(&mut corrupted, cursor.as_bytes())?;
        corrupted.as_bytes_mut()[total - len + index] = 2;
        assert_invalid::<Vec<bool>>(&corrupted);
    }
    Ok(())
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Validated {
    enums: Vec<DataEnum>,
    nested: Vec<Nested>,
    flags: [bool; 2],
    chars: Box<[char]>,
    variants: Vec<Discriminants>,
}

/// Overwrites every byte of the serialization of a structure containing
/// validated zero-copy data with several values, checking that checked
/// deserialization never misbehaves (this test is meaningful mainly under
/// Miri).
#[test]
fn test_validated_corruption_sweep() -> Result<()> {
    let w = WithBool {
        flag: true,
        value: 1,
    };
    let validated = Validated {
        enums: vec![DataEnum::A(1), DataEnum::B(true)],
        nested: vec![Nested(1, w, ['é'])],
        flags: [true, false],
        chars: vec!['a', 'ε'].into_boxed_slice(),
        variants: vec![Discriminants::B],
    };
    let cursor = ser(&validated)?;
    assert_eq!(full::<Validated>(cursor.as_bytes())?, validated);
    let values: &[u8] = if cfg!(miri) {
        &[0x00, 0xFF]
    } else {
        &[0x00, 0x01, 0x02, 0x03, 0x04, 0x7F, 0x80, 0xD8, 0xFF]
    };
    for pos in 0..cursor.as_bytes().len() {
        for &value in values {
            let mut corrupted = <AlignedCursor>::new();
            std::io::Write::write_all(&mut corrupted, cursor.as_bytes())?;
            corrupted.as_bytes_mut()[pos] = value;
            let bytes = corrupted.as_bytes();
            let _ = full::<Validated>(bytes);
            let _ = <Validated>::deserialize_eps_checked(bytes);
        }
    }
    Ok(())
}

// Iterators are serialized as vectors, and their constants are those of
// vectors

type BoolIter = SerIter<bool, core::slice::Iter<'static, bool>>;
type U32Iter = SerIter<u32, core::slice::Iter<'static, u32>>;
type StringIter = SerIter<String, core::slice::Iter<'static, String>>;

const _: () = assert!(<BoolIter as Checkable>::NO_PADDING);
const _: () = <BoolIter as Checkable>::ASSERTIONS;
const _: () = assert!(!<BoolIter as Checkable>::NO_BIT_SCAN);
const _: () = assert!(<U32Iter as Checkable>::NO_BIT_SCAN);
const _: () = assert!(<U32Iter as Checkable>::NO_UTF8_SCAN);
const _: () = assert!(<StringIter as Checkable>::NO_BIT_SCAN);
const _: () = assert!(!<StringIter as Checkable>::NO_UTF8_SCAN);

#[test]
fn test_ser_iter() -> Result<()> {
    let flags = vec![true, false, true];
    let cursor = ser(&SerIter::<bool, _>::new(flags.iter()))?;
    assert_eq!(cursor.as_bytes(), ser(&flags)?.as_bytes());
    assert_eq!(full::<Vec<bool>>(cursor.as_bytes())?, flags);
    assert_eq!(
        <Vec<bool>>::deserialize_eps_checked(cursor.as_bytes())?,
        flags.as_slice()
    );

    let names = vec!["a".to_string(), "ε".to_string()];
    let cursor = ser(&SerIter::<String, _>::new(names.iter()))?;
    assert_eq!(cursor.as_bytes(), ser(&names)?.as_bytes());
    assert_eq!(full::<Vec<String>>(cursor.as_bytes())?, names);
    assert_eq!(
        <Vec<String>>::deserialize_eps_checked(cursor.as_bytes())?,
        vec!["a", "ε"]
    );
    Ok(())
}

// A field without type parameters is fully deserialized also by ε-copy
// deserialization, from a backend whose length is known
#[derive(Epserde, Debug, PartialEq)]
struct Bits {
    v: Vec<bool>,
}

/// Returns the bytes of the cursor with the length of a trailing vector of `n`
/// one-byte elements replaced by `len`.
fn with_len(cursor: &AlignedCursor, n: usize, len: usize) -> AlignedCursor {
    let mut tail = len.to_ne_bytes().to_vec();
    tail.extend_from_slice(&cursor.as_bytes()[cursor.as_bytes().len() - n..]);
    corrupt_tail(cursor, &tail)
}

#[test]
fn test_known_length() -> Result<()> {
    let flags = Bits {
        v: vec![true, false, true],
    };
    let cursor = ser(&flags)?;
    assert_eq!(Bits::deserialize_eps_checked(cursor.as_bytes())?, flags);
    // The vector is allocated at once and validated
    assert!(matches!(
        Bits::deserialize_eps_checked(corrupt_tail(&cursor, &[2]).as_bytes()),
        Err(Error::InvalidValue(_))
    ));
    // A vector longer than the input is rejected
    for len in [4, 1 << 30, usize::MAX >> 1] {
        assert!(matches!(
            Bits::deserialize_eps_checked(with_len(&cursor, 3, len).as_bytes()),
            Err(Error::ReadError | Error::CapacityOverflow)
        ));
    }

    // The length of a file is known, too
    let dir = std::env::temp_dir().join(format!("epserde_test_known_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("data");
    let v: Vec<u16> = (0..60_000).collect();
    v.store_checked(&path)?;
    assert_eq!(<Vec<u16>>::load_full_checked(&path)?, v);
    flags.store_checked(&path)?;
    assert_eq!(Bits::load_full_checked(&path)?, flags);
    std::fs::write(&path, corrupt_tail(&cursor, &[2]).as_bytes())?;
    assert!(Bits::load_full_checked(&path).is_err());
    std::fs::write(&path, with_len(&cursor, 3, 1 << 30).as_bytes())?;
    assert!(Bits::load_full_checked(&path).is_err());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

// The length of a file is just a hint for load_full_checked, so a file whose
// length does not fit a 32-bit isize can be loaded on all architectures (the
// file is sparse, and only its first bytes are read)
#[cfg(all(unix, not(miri)))]
#[test]
fn test_long_file() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("epserde_test_long_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("data");
    let v: Vec<u64> = (0..1000).collect();
    for len in [3 << 30, 5 << 30] {
        v.store_checked(&path)?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_len(len)?;
        assert_eq!(<Vec<u64>>::load_full_checked(&path)?, v);
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

// A FIFO reports a length of zero, which is only a hint for load_full_checked,
// and makes load_mem_checked and load_mmap_checked read the content first
#[cfg(all(unix, not(miri)))]
#[test]
fn test_fifo() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("epserde_test_fifo_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("fifo");
    anyhow::ensure!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()?
            .success()
    );
    let v: Vec<u64> = (0..300_000).collect();
    let bytes = ser(&v)?.as_bytes().to_vec();
    // Writes the serialized data to the FIFO while the closure reads it
    let through_fifo = |load: &dyn Fn() -> Result<Vec<u64>>| -> Result<Vec<u64>> {
        let writer_path = path.clone();
        let writer_bytes = bytes.clone();
        let writer = std::thread::spawn(move || std::fs::write(writer_path, writer_bytes));
        let result = load();
        writer
            .join()
            .map_err(|_| anyhow::anyhow!("writer panicked"))??;
        result
    };
    assert_eq!(through_fifo(&|| <Vec<u64>>::load_full_checked(&path))?, v);
    assert_eq!(
        through_fifo(&|| Ok(<Vec<u64>>::load_mem_checked(&path)?.uncase().to_vec()))?,
        v
    );
    #[cfg(feature = "mmap")]
    assert_eq!(
        through_fifo(&|| Ok(<Vec<u64>>::load_mmap_checked(&path, Flags::empty())?
            .uncase()
            .to_vec()))?,
        v
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

// A hand-written implementation of Serialize that does not flush the writer;
// before writing, it waits for the given thread
struct NoFlush(std::sync::Mutex<Option<std::thread::JoinHandle<()>>>);

impl Serialize for NoFlush {
    unsafe fn ser_on_field_write(
        &self,
        backend: &mut impl epserde::ser::WriteWithNames,
    ) -> epserde::ser::Result<()> {
        if let Some(thread) = self.0.lock().ok().and_then(|mut thread| thread.take()) {
            thread.join().ok();
        }
        backend.write_all(&[0; 16])
    }
}

// SAFETY: the type writes only initialized bytes, and cannot be deserialized
unsafe impl Checkable for NoFlush {
    epserde::checkable_constants!();
}

// The methods storing to a file must report the errors of the last write also
// if the implementation of Serialize does not flush: here the last write fails
// because the reader of a FIFO has been closed
#[cfg(all(unix, not(miri)))]
#[test]
fn test_store_last_write_error() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("epserde_test_flush_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("fifo");
    anyhow::ensure!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()?
            .success()
    );
    let value = || {
        let path = path.clone();
        // Opens the FIFO, unblocking the writer, and immediately closes it
        let reader = std::thread::spawn(move || drop(std::fs::File::open(path)));
        NoFlush(std::sync::Mutex::new(Some(reader)))
    };
    assert!(matches!(
        value().store_checked(&path),
        Err(epserde::ser::Error::IoError(_))
    ));
    // SAFETY: the type writes only initialized bytes
    assert!(matches!(
        unsafe { value().store_unchecked(&path) },
        Err(epserde::ser::Error::IoError(_))
    ));
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

// A hand-written type storing a vector as an embedded blob, which it
// deserializes with a backend created in the same mode as the one it is given
#[derive(Debug, PartialEq)]
struct Framed(Vec<bool>);

mod framed {
    use super::Framed;
    use core::hash::Hash;
    use epserde::deser::{
        self, DeserEpsInner, DeserFullInner, HasDeserType, ReadWithPos, ReaderWithPos, SliceWithPos,
    };
    use epserde::prelude::Checkable;
    use epserde::ser::{self, SerInner, WriteWithNames, WriterWithPos};
    use epserde::traits::{AlignHash, CopyType, Deep, PadTo, TypeHash};

    unsafe impl CopyType for Framed {
        type Copy = Deep;
    }

    impl TypeHash for Framed {
        fn type_hash(hasher: &mut impl core::hash::Hasher) {
            "Framed".hash(hasher);
        }
    }

    impl AlignHash for Framed {
        fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
    }

    impl PadTo for Framed {
        const PAD_TO: usize = 1;
    }

    impl SerInner for Framed {
        type SerType = Self;
        const IS_ZERO_COPY: bool = false;
        unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
            let mut blob = Vec::new();
            unsafe { self.0._ser_inner(&mut WriterWithPos::new(&mut blob)) }?;
            unsafe { backend.write("blob", &blob) }
        }
    }

    impl HasDeserType for Framed {
        type DeserType<'a> = Self;
        epserde::check_covariance!();
    }

    impl DeserFullInner for Framed {
        unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
            let blob = unsafe { <Vec<u8>>::_deser_full_inner(backend) }?;
            let mut blob = blob.as_slice();
            let mut inner = if backend.is_checked() {
                ReaderWithPos::new_checked(&mut blob)
            } else {
                ReaderWithPos::new(&mut blob)
            };
            Ok(Framed(unsafe {
                <Vec<bool>>::_deser_full_inner(&mut inner)
            }?))
        }
    }

    impl DeserEpsInner for Framed {
        const EPS_ALIGN_OF: usize = <Vec<u8>>::EPS_ALIGN_OF;

        unsafe fn _deser_eps_inner<'a>(
            backend: &mut SliceWithPos<'a>,
        ) -> deser::Result<Self::DeserType<'a>> {
            let blob = unsafe { <Vec<u8>>::_deser_eps_inner(backend) }?;
            let mut inner = if backend.is_checked() {
                SliceWithPos::new_checked(blob)
            } else {
                SliceWithPos::new(blob)
            };
            Ok(Framed(unsafe {
                <Vec<bool>>::_deser_full_inner(&mut inner)
            }?))
        }
    }

    // SAFETY: the deserialization code creates backends in the same mode as
    // the one it is given
    unsafe impl Checkable for Framed {
        epserde::checkable_constants!(Vec<u8>, Vec<bool>);
    }
}

#[test]
fn test_sub_backend() -> Result<()> {
    let framed = Framed(vec![true, false]);
    let cursor = ser(&framed)?;
    assert_eq!(
        Framed::deserialize_full_checked(&mut cursor.as_bytes())?,
        framed
    );
    assert_eq!(Framed::deserialize_eps_checked(cursor.as_bytes())?, framed);
    // An invalid boolean in the blob is detected by the backends created by
    // the deserialization code
    let corrupted = corrupt_tail(&cursor, &[2]);
    assert!(matches!(
        Framed::deserialize_full_checked(&mut corrupted.as_bytes()),
        Err(Error::InvalidValue(_))
    ));
    assert!(matches!(
        Framed::deserialize_eps_checked(corrupted.as_bytes()),
        Err(Error::InvalidValue(_))
    ));
    Ok(())
}

// Packed structures: fields at unaligned offsets are validated, and ε-copy
// deserialization references the elements in place
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, packed)]
#[epserde(zero_copy, no_padding)]
struct Tight {
    a: u8,
    b: u32,
    c: bool,
}

// A packed structure with padding, and an over-aligned one
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, packed(2))]
#[epserde(zero_copy)]
struct Packed2 {
    a: u8,
    b: u32,
    c: bool,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, align(8))]
#[epserde(zero_copy)]
struct Aligned8 {
    a: u32,
    c: bool,
}

#[test]
fn test_packed_and_aligned() -> Result<()> {
    let v = vec![
        Tight {
            a: 1,
            b: 2,
            c: true,
        },
        Tight {
            a: 3,
            b: 4,
            c: false,
        },
    ];
    let cursor = ser(&v)?;
    assert_eq!(full::<Vec<Tight>>(cursor.as_bytes())?, v);
    assert_eq!(
        <Vec<Tight>>::deserialize_eps_checked(cursor.as_bytes())?,
        v.as_slice()
    );
    // The last byte is the field c of the last element, at offset 5
    let corrupted = corrupt_tail(&cursor, &[2]);
    assert!(matches!(
        full::<Vec<Tight>>(corrupted.as_bytes()),
        Err(Error::InvalidValue(_))
    ));
    assert!(matches!(
        <Vec<Tight>>::deserialize_eps_checked(corrupted.as_bytes()),
        Err(Error::InvalidValue(_))
    ));

    // Types with padding can be deserialized with arbitrary padding bytes:
    // in Packed2, the bytes at offsets 1 and 7; in Aligned8, those from 5 to 7
    let packed = vec![
        Packed2 {
            a: 7,
            b: 9,
            c: true,
        };
        2
    ];
    let aligned = vec![Aligned8 { a: 9, c: true }; 2];
    for padding in [0, 0xFF] {
        let mut cursor = ser(&packed)?;
        let len = cursor.as_bytes().len();
        for i in [len - 16 + 1, len - 16 + 7, len - 8 + 1, len - 8 + 7] {
            cursor.as_bytes_mut()[i] = padding;
        }
        assert_eq!(full::<Vec<Packed2>>(cursor.as_bytes())?, packed);
        assert_eq!(
            <Vec<Packed2>>::deserialize_eps_checked(cursor.as_bytes())?,
            packed.as_slice()
        );

        let mut cursor = ser(&aligned)?;
        let len = cursor.as_bytes().len();
        for elem in [len - 16, len - 8] {
            cursor.as_bytes_mut()[elem + 5..elem + 8].fill(padding);
        }
        assert_eq!(full::<Vec<Aligned8>>(cursor.as_bytes())?, aligned);
        assert_eq!(
            <Vec<Aligned8>>::deserialize_eps_checked(cursor.as_bytes())?,
            aligned.as_slice()
        );
    }
    Ok(())
}
