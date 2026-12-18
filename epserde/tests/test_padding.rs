/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Serialization of zero-copy types with padding, whose padding bytes must be
//! replaced with zeros.

#![cfg(feature = "derive")]

use anyhow::Result;
use core::fmt::Debug;
use epserde::deser::DeserType;
use epserde::impls::iter::SerIter;
use epserde::prelude::*;
use epserde::ser::{WriteNoStd, WriteWithNames};

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padded {
    a: u8,
    b: u32,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Nested<T: ZeroCopy>(u32, T, u16);

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, align(16))]
#[epserde(zero_copy)]
struct Aligned {
    c: char,
    b: bool,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, packed(2))]
#[epserde(zero_copy)]
struct Packed {
    b: bool,
    c: u32,
    d: Padded,
    e: u8,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, packed)]
#[epserde(zero_copy)]
struct Tight {
    a: u8,
    b: u32,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, i16)]
#[epserde(zero_copy)]
enum Data<T: ZeroCopy> {
    Empty = -2,
    Byte(u8),
    Named { a: u8, r#type: u32 } = 7,
    Inner(T),
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, packed)]
#[epserde(zero_copy)]
struct Two(Data<u8>, u8, Data<u8>);

/// An enum of 4 bytes.
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum Small {
    Empty,
    Byte(u8),
    Short(u16),
}

/// An enum of 6 bytes with a variant without padding.
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
#[epserde(zero_copy)]
enum Bytes {
    One(u8),
    Five([u8; 5]),
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
enum Filled {
    A(u32),
    B(u16, u16),
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Zst;

/// Asserts the value of NO_PADDING_BYTES, which is the value of NO_PADDING in
/// SerInner, too.
macro_rules! assert_no_padding_is {
    ($value:literal: $($ty:ty),* $(,)?) => {$(
        const _: () = assert!(<$ty as ZeroCopy>::NO_PADDING_BYTES == $value);
        const _: () = assert!(<$ty as SerInner>::NO_PADDING == $value);
    )*};
}

// The padding of the fields is padding, too
assert_no_padding_is!(false: Padded, Nested<u32>, Nested<Padded>, (Padded, Padded));
assert_no_padding_is!(false: [[Padded; 2]; 1], Aligned, Packed, Data<u8>, Data<Padded>);
assert_no_padding_is!(true: Tight, Filled, Zst, [Padded; 0], (char, char), bool, Nested<[u16; 1]>);

// The number of padding kinds is that of the possible positions of padding
// bytes, or zero if it is unknown
const _: () = {
    assert!(Padded::__PADDING_KINDS == 1);
    assert!(Nested::<Padded>::__PADDING_KINDS == 1);
    assert!(<[(Padded, Padded); 2]>::__PADDING_KINDS == 1);
    assert!(Packed::__PADDING_KINDS == 1);
    assert!(Data::<u8>::__PADDING_KINDS == 4);
    assert!(Data::<Padded>::__PADDING_KINDS == 4);
    assert!(Data::<Data<u8>>::__PADDING_KINDS == 0);
    assert!(Nested::<Data<u8>>::__PADDING_KINDS == 4);
    assert!(Nested::<Nested<Data<u8>>>::__PADDING_KINDS == 4);
    assert!(Two::__PADDING_KINDS == 16);
    assert!(<[Data<u8>; 2]>::__PADDING_KINDS == 0);
};

/// Returns a copy of the given values in which the bytes corresponding to None
/// in the given layout, which must be the padding bytes, are 0xFF.
fn dirty<T: ZeroCopy>(values: &[T], layout: &[Option<u8>]) -> Vec<T> {
    assert_eq!(size_of_val(values), layout.len());
    let mut res = values.to_vec();
    let ptr = res.as_mut_ptr() as *mut u8;
    for (i, _) in layout.iter().enumerate().filter(|(_, b)| b.is_none()) {
        // SAFETY: the pointer is within the content of the vector, and writing
        // padding bytes does not change the values
        unsafe { ptr.add(i).write(0xFF) };
    }
    res
}

/// Returns the expected serialized bytes for the given layout.
fn expected(layout: &[Option<u8>]) -> Vec<u8> {
    layout.iter().map(|b| b.unwrap_or(0)).collect()
}

/// A number of padding bytes in a layout.
struct Pad(usize);

/// Part of a layout: the bytes of an integer, or padding.
trait Part {
    fn bytes(self) -> Vec<Option<u8>>;
}

impl Part for Pad {
    fn bytes(self) -> Vec<Option<u8>> {
        vec![None; self.0]
    }
}

macro_rules! impl_part {
    ($($ty:ty),*) => {$(
        impl Part for $ty {
            fn bytes(self) -> Vec<Option<u8>> {
                self.to_ne_bytes().into_iter().map(Some).collect()
            }
        }
    )*};
}

impl_part!(u8, u16, i16, u32);

/// Concatenates the given parts of a layout.
macro_rules! layout {
    ($($e:expr),* $(,)?) => { [$(Part::bytes($e)),*].concat() };
}

/// Serializes a value.
fn ser(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut cursor = <AlignedCursor>::new();
    // SAFETY: the types of the tests have derived implementations
    unsafe { value.serialize_unchecked(&mut cursor)? };
    Ok(cursor.as_bytes().to_vec())
}

/// Checks that the serialized form of a vector of the given values ends with
/// the bytes of the given layout, with zeros as padding whatever its content,
/// and that the values can be deserialized.
fn check<T>(values: &[T], layout: &[Option<u8>]) -> Result<()>
where
    T: ZeroCopy + PartialEq + Debug,
    Vec<T>: Serialize + Deserialize + for<'a> HasDeserType<DeserType<'a> = &'a [T]>,
{
    let name = core::any::type_name::<T>();
    let values = dirty(values, layout);
    let expected = expected(layout);
    let bytes = ser(&values)?;
    assert_eq!(&bytes[bytes.len() - expected.len()..], expected, "{name}");

    // The same bytes are written by the other sequences
    let boxed = values.clone().into_boxed_slice();
    assert_eq!(ser(&boxed)?, bytes, "{name}");
    assert_eq!(ser(&values.as_slice())?, bytes, "{name}");
    assert_eq!(ser(&SerIter::<T, _>::from(values.iter()))?, bytes, "{name}");

    // Single values
    for (value, expected) in values.iter().zip(expected.chunks(size_of::<T>())) {
        let mut out = vec![];
        value._ser_inner(&mut ser::WriterWithPos::new(&mut out))?;
        assert_eq!(out, expected, "{name}");
    }

    let cursor = <AlignedCursor>::from_slice(&bytes);
    // SAFETY: the data has been just serialized
    unsafe {
        let full = <Vec<T>>::deserialize_full_unchecked(&mut cursor.as_bytes())?;
        assert_eq!(full, values, "{name}");
        let eps: DeserType<'_, Vec<T>> = <Vec<T>>::deserialize_eps_unchecked(cursor.as_bytes())?;
        assert_eq!(eps, values.as_slice(), "{name}");
    }
    Ok(())
}

#[test]
fn test_structs() -> Result<()> {
    let p = |a, b| Padded { a, b };
    check(
        &[p(1, 2), p(3, u32::MAX)],
        &layout![1_u8, Pad(3), 2_u32, 3_u8, Pad(3), u32::MAX],
    )?;
    check(
        &[Nested(1, p(2, 3), 4)],
        &layout![1_u32, 2_u8, Pad(3), 3_u32, 4_u16, Pad(2)],
    )?;
    check(
        &[Nested(1, [(p(2, 3), p(4, 5))], 6)],
        &layout![
            1_u32,
            2_u8,
            Pad(3),
            3_u32,
            4_u8,
            Pad(3),
            5_u32,
            6_u16,
            Pad(2)
        ],
    )?;
    check(
        &[Aligned { c: 'a', b: true }],
        &layout!['a' as u32, 1_u8, Pad(3), Pad(8)],
    )?;
    check(
        &[Packed {
            b: true,
            c: 2,
            d: p(3, 4),
            e: 5,
        }],
        &layout![1_u8, Pad(1), 2_u32, 3_u8, Pad(3), 4_u32, 5_u8, Pad(1)],
    )
}

#[test]
fn test_enums() -> Result<()> {
    let p = Padded { a: 8, b: 9 };
    check(
        &[
            Data::Empty,
            Data::Byte(1),
            Data::Named { a: 2, r#type: 3 },
            Data::Inner(p),
        ],
        &layout![
            -2_i16,
            Pad(2),
            Pad(8), // Empty
            -1_i16,
            Pad(2),
            1_u8,
            Pad(3),
            Pad(4), // Byte
            7_i16,
            Pad(2),
            2_u8,
            Pad(3),
            3_u32, // Named
            8_i16,
            Pad(2),
            8_u8,
            Pad(3),
            9_u32, // Inner
        ],
    )
}

#[derive(Epserde, Debug, PartialEq)]
struct Deep<V> {
    v: V,
    single: Padded,
    tuple: (Padded, Padded),
    name: String,
}

// Types without padding are written directly
#[test]
fn test_no_padding() -> Result<()> {
    check(
        &[Tight { a: 1, b: 2 }, Tight { a: 3, b: 4 }],
        &layout![1_u8, 2_u32, 3_u8, 4_u32],
    )?;
    check(
        &[Filled::A(1), Filled::B(2, 3)],
        &layout![0_u32, 1_u32, 1_u32, 2_u16, 3_u16],
    )
}

#[test]
fn test_deep() -> Result<()> {
    let layout = layout![1_u8, Pad(3), 2_u32];
    let p = Padded { a: 1, b: 2 };
    let value = Deep {
        v: dirty(&[p], &layout),
        single: p,
        tuple: (p, p),
        name: "ε".to_string(),
    };
    let bytes = ser(&value)?;
    let cursor = <AlignedCursor>::from_slice(&bytes);
    // SAFETY: the data has been just serialized
    let eps = unsafe { <Deep<Vec<Padded>>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(eps.v, value.v.as_slice());
    assert_eq!(eps.single, value.single);
    assert_eq!(eps.tuple, value.tuple);
    // An ε-copy deserialized value is serialized as the original one
    assert_eq!(ser(&eps)?, bytes);

    {
        let mut cursor = <AlignedCursor>::new();
        value.serialize_checked(&mut cursor)?;
        assert_eq!(cursor.as_bytes(), bytes);
        let full = <Deep<Vec<Padded>>>::deserialize_full_checked(&mut cursor.as_bytes())?;
        assert_eq!(full, value);
    }
    Ok(())
}

/// Checks the serialization of vectors of the given values, repeated, at
/// different positions of the output.
fn check_long<T>(values: &[T], layout: &[Option<u8>], lens: &[usize]) -> Result<()>
where
    T: ZeroCopy,
{
    let name = core::any::type_name::<T>();
    for len in lens.iter().map(|len| len / size_of_val(values) + 1) {
        let layout = layout.repeat(len);
        let values = dirty(&values.repeat(len), &layout);
        let expected = expected(&layout);
        let positions: &[usize] = if cfg!(miri) {
            &[1]
        } else {
            &[0, 1, 100, 4095, 4096, 4097]
        };
        for &pos in positions {
            let mut out = vec![];
            let mut backend = ser::WriterWithPos::new(&mut out);
            backend.write_all(&vec![1; pos])?;
            backend.write_values(&values)?;
            assert_eq!(out.len() - pos, expected.len(), "{name} {len} {pos}");
            // Do not print megabytes in case of failure
            assert!(out[pos..] == expected, "{name} {len} {pos}");
        }
    }
    Ok(())
}

// Long sequences are written in pieces, clearing padding bytes with a mask if
// their position does not depend on the values (Miri takes a long time on long
// sequences)
#[test]
fn test_long() -> Result<()> {
    const LENS: &[usize] = if cfg!(miri) {
        &[9000]
    } else {
        &[
            1000, 1024, 5000, 8191, 8192, 9000, 70_000, 131_071, 131_072, 135_000, 140_000, 400_000,
        ]
    };
    let p = |a, b| Padded { a, b };
    let padded = layout![1_u8, Pad(3), 2_u32, 3_u8, Pad(3), 4_u32];
    check_long(&[p(1, 2), p(3, 4)], &padded, LENS)?;
    // 12 and 8 bytes
    check_long(
        &[Nested(1, 2_u32, 3), Nested(4, 5_u32, 6)],
        &layout![1_u32, 2_u32, 3_u16, Pad(2), 4_u32, 5_u32, 6_u16, Pad(2)],
        LENS,
    )?;
    check_long(
        &[Nested(1, 2_u8, 3), Nested(4, 5_u8, 6)],
        &layout![1_u32, 2_u8, Pad(1), 3_u16, 4_u32, 5_u8, Pad(1), 6_u16],
        LENS,
    )?;
    check_long(
        &[Packed {
            b: true,
            c: 2,
            d: p(3, 4),
            e: 5,
        }],
        &layout![1_u8, Pad(1), 2_u32, 3_u8, Pad(3), 4_u32, 5_u8, Pad(1)],
        LENS,
    )?;
    // Padding bytes depend on the variant. The last byte of the enum is padding
    // only in some of the variants
    check_long(
        &[Small::Short(0xFFFE), Small::Empty, Small::Byte(1)],
        &layout![
            2_u8,
            Pad(1),
            0xFFFE_u16,
            0_u8,
            Pad(3),
            1_u8,
            Pad(1),
            1_u8,
            Pad(1)
        ],
        LENS,
    )?;
    check_long(
        &[Small::Byte(u8::MAX), Small::Short(1), Small::Short(0xFFFE)],
        &layout![
            1_u8,
            Pad(1),
            u8::MAX,
            Pad(1),
            2_u8,
            Pad(1),
            1_u16,
            2_u8,
            Pad(1),
            0xFFFE_u16
        ],
        LENS,
    )?;
    check_long(
        &[
            Bytes::One(1),
            Bytes::Five([2, 3, 4, 5, 6]),
            Bytes::Five([7; 5]),
        ],
        &layout![
            0_u8,
            1_u8,
            Pad(4), // One
            1_u8,
            2_u8,
            3_u8,
            4_u8,
            5_u8,
            6_u8, // Five
            1_u8,
            7_u8,
            7_u8,
            7_u8,
            7_u8,
            7_u8, // Five
        ],
        LENS,
    )?;
    // The same inside a structure
    check_long(
        &[
            Data::<u8>::Empty,
            Data::Named {
                a: u8::MAX,
                r#type: u32::MAX,
            },
        ],
        &layout![-2_i16, Pad(10), 7_i16, Pad(2), u8::MAX, Pad(3), u32::MAX],
        LENS,
    )?;
    check_long(
        &[
            Nested(1, Data::<u8>::Empty, 2),
            Nested(3, Data::Named { a: 4, r#type: 5 }, 6),
        ],
        &layout![
            1_u32,
            -2_i16,
            Pad(10),
            2_u16,
            Pad(2), // Empty
            3_u32,
            7_i16,
            Pad(2),
            4_u8,
            Pad(3),
            5_u32,
            6_u16,
            Pad(2), // Named
        ],
        LENS,
    )?;
    // All the combinations of the variants of two fields
    let variants = [
        (Data::<u8>::Empty, layout![-2_i16, Pad(10)]),
        (Data::Byte(1), layout![-1_i16, Pad(2), 1_u8, Pad(7)]),
        (
            Data::Named { a: 2, r#type: 3 },
            layout![7_i16, Pad(2), 2_u8, Pad(3), 3_u32],
        ),
        (Data::Inner(4), layout![8_i16, Pad(2), 4_u8, Pad(7)]),
    ];
    let (mut values, mut arrays, mut layout, mut array_layout) = (vec![], vec![], vec![], vec![]);
    for (a, layout_a) in &variants {
        for (b, layout_b) in &variants {
            values.push(Two(*a, 9, *b));
            layout.extend([&layout_a[..], &[Some(9)], layout_b].concat());
            // The padding kinds of arrays of enums are unknown
            arrays.push([*a, *b]);
            array_layout.extend([&layout_a[..], layout_b].concat());
        }
    }
    check_long(&values, &layout, LENS)?;
    check_long(&arrays, &array_layout, LENS)?;
    // Large values
    let array = layout![1_u8, Pad(3), 2_u32].repeat(125);
    check_long(&[[p(1, 2); 125]], &array, LENS)
}

// Single values larger than the buffer
#[test]
#[cfg_attr(miri, ignore)]
fn test_large_values() -> Result<()> {
    const N: usize = 50_000;
    let layout = layout![1_u8, Pad(3), 2_u32].repeat(N);
    let array: Box<[Padded; N]> = vec![Padded { a: 1, b: 2 }; N].try_into().unwrap();
    check_long(core::slice::from_ref(&*array), &layout, &[1, 1_000_000])
}

#[test]
fn test_lengths() -> Result<()> {
    // Around the size of the buffer on the stack
    for len in [0, 1, 31, 32, 33] {
        let values = vec![Padded { a: 1, b: 2 }; len];
        check(&values, &layout![1_u8, Pad(3), 2_u32].repeat(len))?;
    }
    Ok(())
}

// The schema has a single row for a sequence, also if it is written in chunks
#[test]
fn test_schema() -> Result<()> {
    // Miri takes a long time on more than a chunk
    let len = if cfg!(miri) { 100 } else { 10_000 };
    let layout = layout![1_u8, Pad(3), 2_u32].repeat(len);
    let values = dirty(&vec![Padded { a: 1, b: 2 }; len], &layout);
    let mut cursor = <AlignedCursor>::new();
    // SAFETY: the type has a derived implementation
    let schema = unsafe { values.serialize_with_schema_unchecked(&mut cursor)? };
    assert_eq!(cursor.as_bytes(), ser(&values)?);
    let rows = schema
        .0
        .iter()
        .filter(|row| row.field == "ROOT.zero")
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].size, size_of_val(values.as_slice()));
    assert_eq!(rows[0].offset + rows[0].size, cursor.as_bytes().len());
    Ok(())
}

/// A zero-copy type with padding and hand-written implementations.
mod hand {
    use core::hash::Hash;
    use core::mem::MaybeUninit;
    use epserde::deser::helpers::{deser_eps_zero, deser_full_zero};
    use epserde::prelude::*;
    use epserde::ser::WriteWithNames;
    use epserde::ser::helpers::ser_zero;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Hand {
        pub a: u8,
        pub b: u32,
    }

    impl CopyType for Hand {
        type Copy = Zero;
    }

    // SAFETY: the type is repr(C), its fields are integers, and its padding
    // is the three bytes after the first field
    unsafe impl ZeroCopy for Hand {
        const ANY_BITS: bool = true;

        fn is_valid_bits(_bytes: &[u8]) -> bool {
            true
        }

        const NO_PADDING_BYTES: bool = false;

        fn clear_padding_bytes(&self, bytes: &mut [MaybeUninit<u8>]) {
            bytes[1..4].fill(MaybeUninit::new(0));
        }
    }

    impl TypeHash for Hand {
        fn type_hash(hasher: &mut impl core::hash::Hasher) {
            "Hand".hash(hasher);
        }
    }

    impl AlignHash for Hand {
        fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
    }

    impl PadTo for Hand {
        const PAD_TO: usize = 4;
    }

    impl SerInner for Hand {
        type SerType = Self;
        const IS_ZERO_COPY: bool = true;
        epserde::chain_constants!(; no_padding = false);

        fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
            ser_zero(backend, self)
        }
    }

    impl HasDeserType for Hand {
        type DeserType<'a> = &'a Self;
        epserde::check_covariance!();
    }

    impl DeserFullInner for Hand {
        fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
            deser_full_zero::<Self>(backend)
        }
    }

    impl DeserEpsInner for Hand {
        const EPS_ALIGN_OF: usize = 4;

        fn _deser_eps_inner<'a, M: Mode>(
            backend: &mut SliceWithPos<'a, M>,
        ) -> deser::Result<Self::DeserType<'a>> {
            deser_eps_zero::<Self>(backend)
        }
    }
}

// The padding of a zero-copy type with hand-written implementations is
// cleared by its method
#[test]
fn test_hand_written() -> Result<()> {
    use hand::Hand;
    const _: () = assert!(!<Hand as ZeroCopy>::NO_PADDING_BYTES);
    const _: () = assert!(<Hand as ZeroCopy>::__PADDING_KINDS == 0);
    check(
        &[Hand { a: 1, b: 2 }, Hand { a: 3, b: u32::MAX }],
        &layout![1_u8, Pad(3), 2_u32, 3_u8, Pad(3), u32::MAX],
    )
}
