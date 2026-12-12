/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![cfg(all(feature = "checked", feature = "derive", feature = "std"))]

use anyhow::Result;
use core::fmt::Debug;
use core::num::NonZeroU32;
use epserde::deser::Error;
use epserde::prelude::*;

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, checkable)]
struct Point {
    x: u32,
    y: u32,
}

// Generic zero-copy structures: the absence of padding is checked on each
// instantiation used with a checked serialization method.

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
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

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(checkable)]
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

// Static assertions on the implementations of the marker traits. The negative
// assertions use the usual ambiguity trick: if the type implements the trait,
// both implementations of the helper trait apply, the type parameter of the
// helper trait cannot be inferred, and compilation fails.

macro_rules! assert_impl {
    ($trait:path: $($ty:ty),* $(,)?) => {$(
        const _: fn() = || {
            fn assert_impl<T: ?Sized + $trait>() {}
            assert_impl::<$ty>();
        };
    )*};
}

macro_rules! assert_not_impl {
    ($trait:path: $($ty:ty),* $(,)?) => {$(
        const _: fn() = || {
            trait AmbiguousIfImpl<A> {
                fn some_item() {}
            }
            impl<T: ?Sized> AmbiguousIfImpl<()> for T {}
            #[allow(dead_code)]
            struct Invalid;
            impl<T: ?Sized + $trait> AmbiguousIfImpl<Invalid> for T {}
            let _ = <$ty as AmbiguousIfImpl<_>>::some_item;
        };
    )*};
}

// Values with a validity invariant are checked when read by value, but they
// are not AnyBits, as sequences of them would be ε-copy deserialized in
// place.
assert_impl!(Checkable: bool, char, NonZeroU32, Option<bool>, Vec<Option<bool>>, Vec<Option<char>>);
assert_not_impl!(AnyBits: bool, char, NonZeroU32);
assert_not_impl!(
    Checkable: Vec<bool>,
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
);

// Types accepting every bit pattern, without padding
assert_impl!(
    AnyBits: u8,
    u64,
    f64,
    usize,
    (),
    [u32; 4],
    (u16, u16),
    Point,
    [Point; 2],
    Counters<3>,
    Pair<u32, f32>,
);
assert_impl!(
    Checkable: Vec<u32>,
    Box<[f32]>,
    &[u8],
    [u32; 4],
    (u16, u16),
    Vec<Point>,
    String,
    Box<str>,
    &str,
    Vec<String>,
    Box<Option<char>>,
);

// The derived implementations must bound every field of every variant: the
// type parameter occurs in a single field of the struct, and in the last
// variant of the enum only.

#[derive(Epserde)]
#[epserde(checkable)]
#[allow(dead_code)]
struct DerivedStruct<T> {
    a: u32,
    #[epserde(force_full_copy)]
    b: Vec<T>,
}

#[derive(Epserde)]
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
    DerivedEnum<u32>,
    DerivedEnum<Option<char>>,
    Shape<Vec<Point>>,
    Item,
);
assert_not_impl!(
    Checkable: DerivedStruct<bool>,
    DerivedStruct<char>,
    DerivedEnum<bool>,
    DerivedEnum<NonZeroU32>,
    Shape<Vec<bool>>,
);

// Types without the attribute are checkable automatically when their fields
// are; otherwise, the implementation does not apply, and the type compiles.

#[derive(Epserde)]
#[allow(dead_code)]
struct NotCheckable {
    flags: Vec<bool>,
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
#[allow(dead_code)]
enum ZeroCopyEnum {
    A,
    B,
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
#[allow(dead_code)]
struct WithBool {
    flag: bool,
    value: u8,
}

// Zero-copy enums are not checkable even by value, as their tags are not
// validated.
assert_not_impl!(
    Checkable: NotCheckable,
    ZeroCopyEnum,
    Vec<ZeroCopyEnum>,
    Option<ZeroCopyEnum>,
    WithBool,
);
assert_not_impl!(AnyBits: ZeroCopyEnum, WithBool);
assert_impl!(Checkable: Item);

// A structure with padding implements the trait, but the padding is detected
// at compile time when it is used with a checked serialization method (see the
// compile_fail doctests in the checked module), or by assert_checkable!.

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
#[allow(dead_code)]
struct Padding {
    a: u8,
    b: u32,
}

assert_impl!(Checkable: Padding);

epserde::assert_checkable!(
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
fn test_compatible_with_unchecked() -> Result<()> {
    // Data serialized with the unchecked API can be read by the checked one,
    // and vice versa.
    let v = vec!["a".to_string(), "b".to_string()];
    let mut cursor = <AlignedCursor>::new();
    unsafe { v.serialize(&mut cursor)? };
    assert_eq!(full::<Vec<String>>(cursor.as_bytes())?, v);

    let cursor = ser(&v)?;
    let w = unsafe { <Vec<String>>::deserialize_eps(cursor.as_bytes())? };
    assert_eq!(w, v);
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

// Types containing a structure with padding must compile (their Checkable
// implementations must not evaluate the padding assertion eagerly), work with
// the unchecked methods, and be deserialized by the checked methods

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
    unsafe { d.serialize(&mut cursor)? };
    let e = unsafe { <DeepWithPadded>::deserialize_eps(cursor.as_bytes())? };
    assert_eq!(e.v, d.v.as_slice());

    let g = GenericWithPadded {
        v: vec![p],
        t: 3_u32,
    };
    let mut cursor = <AlignedCursor>::new();
    unsafe { g.serialize(&mut cursor)? };
    let f = unsafe { <GenericWithPadded<u32>>::deserialize_full(&mut cursor.as_bytes())? };
    assert_eq!(f, g);

    let z = [ZeroCopyWithPadded { p, x: 4 }];
    let mut cursor = <AlignedCursor>::new();
    unsafe { z.serialize(&mut cursor)? };
    let e = unsafe { <[ZeroCopyWithPadded; 1]>::deserialize_eps(cursor.as_bytes())? };
    assert_eq!(*e, z);
    let e = <[ZeroCopyWithPadded; 1]>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(*e, z);
    let f = <[ZeroCopyWithPadded; 1]>::deserialize_full_checked(&mut cursor.as_bytes())?;
    assert_eq!(f, z);

    let mut cursor = <AlignedCursor>::new();
    unsafe { d.serialize(&mut cursor)? };
    let e = <DeepWithPadded>::deserialize_eps_checked(cursor.as_bytes())?;
    assert_eq!(e.v, d.v.as_slice());
    let f = <DeepWithPadded>::deserialize_full_checked(&mut cursor.as_bytes())?;
    assert_eq!(f, d);
    Ok(())
}

#[test]
fn test_padded_arbitrary_padding() -> Result<()> {
    let v = vec![Padded { a: 1, b: 2 }, Padded { a: 3, b: 4 }];
    let mut cursor = <AlignedCursor>::new();
    unsafe { v.serialize(&mut cursor)? };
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
