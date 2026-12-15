/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![cfg(feature = "derive")]

use anyhow::Result;
use core::marker::PhantomData;
use core::ops::{Bound, ControlFlow, Range, RangeFrom, RangeFull, RangeInclusive};
use epserde::prelude::*;
use std::rc::Rc;

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Block([u8; 64]);

/// Returns whether a value can be ε-copy deserialized from memory that is
/// aligned to a given power of two, but not to the next one.
fn deser_at<T: Serialize + Deserialize>(value: &T, align: usize) -> Result<bool> {
    let mut cursor = <AlignedCursor>::new();
    // SAFETY: the types of the tests have standard or derived implementations
    unsafe { value.serialize_unchecked(&mut cursor)? };
    let data = cursor.as_bytes();

    let mut mem = vec![Block([0; 64]); data.len().div_ceil(64) + 8];
    // SAFETY: a Block is an array of bytes
    let mem: &mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(mem.as_mut_ptr().cast(), mem.len() * 64) };
    let start = mem.as_ptr().align_offset(2 * align) + align;
    mem[start..start + data.len()].copy_from_slice(data);
    let data = &mem[start..start + data.len()];
    assert_eq!(data.as_ptr() as usize % (2 * align), align);

    // SAFETY: the data has been just serialized
    match unsafe { T::deserialize_eps_unchecked(data) } {
        Ok(_) => Ok(true),
        Err(deser::Error::AlignmentError) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Checks that the alignment of a type is the expected one, that it is
/// sufficient, and, if `tight` is true, that it is necessary.
fn check<T: Serialize + Deserialize>(value: T, expected: usize, tight: bool) -> Result<()> {
    let name = core::any::type_name::<T>();
    let align = T::eps_align_of();
    assert_eq!(align, expected, "{name}");
    assert!(align.is_power_of_two(), "{name}");
    assert!(deser_at(&value, align)?, "{name}");
    if tight {
        assert!(!deser_at(&value, align / 2)?, "{name}");
    }
    Ok(())
}

#[test]
fn test_zero_copy() -> Result<()> {
    check(1_u8, 1, false)?;
    check(1_u64, 1, false)?;
    check(1_u128, 1, false)?;
    check(true, 1, false)?;
    check('a', 1, false)?;
    check(core::num::NonZeroU64::MIN, 1, false)?;
    check([1_u16; 4], 2, true)?;
    check([[1_u128; 2]; 2], 16, true)?;
    check((1_u32, 2_u32), 4, true)?;
    check([core::num::NonZeroU64::MIN; 2], 8, true)?;
    check(['a'; 2], 4, true)?;
    // Types with PadTo::pad_to() == 0
    check((), 1, false)?;
    check(RangeFull, 1, false)?;
    check(PhantomData::<u64>, 1, false)
}

#[test]
fn test_standard() -> Result<()> {
    check(vec![1_u8], 1, false)?;
    check(vec![1_u16], 2, true)?;
    check(vec![1_u128], 16, true)?;
    check(vec![1_u128].into_boxed_slice(), 16, true)?;
    check(vec![vec![1_u128]], 16, true)?;
    check([vec![1_u128], vec![]], 16, true)?;
    check(Some(vec![1_u128]), 16, true)?;
    check(Some(1_u128), 1, false)?;
    check(vec![Some(1_u128)], 1, false)?;
    check([Some(1_u128), None], 1, false)?;
    check(vec![Some(1_u128)].into_boxed_slice(), 1, false)?;
    check(Box::new(1_u128), 1, false)?;
    check("a".to_string(), 1, false)?;
    check("a".to_string().into_boxed_str(), 1, false)?;
    check(Box::new(vec![1_u128]), 16, true)?;
    check(Rc::new(1_u8), 1, false)?;
    check(
        Range {
            start: 0_u128,
            end: 1,
        },
        1,
        false,
    )?;
    check(
        RangeFrom {
            start: vec![1_u128],
        },
        16,
        true,
    )?;
    check(RangeInclusive::new(0_u128, 1), 1, false)?;
    check(Bound::Included(vec![1_u128]), 16, true)?;
    check(ControlFlow::<u8, _>::Continue(vec![1_u128]), 16, true)?;
    check(ControlFlow::<_, u8>::Break(vec![1_u128]), 16, true)?;
    check(Ok::<_, u8>(vec![1_u128]), 16, true)?;
    check(Err::<u8, _>(vec![1_u128]), 16, true)
}

#[derive(Epserde, Clone, Copy, Debug, PartialEq)]
#[epserde(zero_copy)]
#[repr(C, align(32))]
struct Aligned([u8; 32]);

#[derive(Epserde, Clone, Copy, Debug, PartialEq)]
#[epserde(zero_copy)]
#[repr(C, u8)]
enum ZeroEnum {
    A(u64),
    B([u8; 8]),
}

#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct Unit;

#[derive(Epserde, Debug, PartialEq)]
struct Deep<A, const N: usize> {
    a: A,
    s: String,
    n: [u16; N],
}

#[derive(Epserde, Debug, PartialEq)]
struct Prims {
    a: u64,
    b: u128,
    c: char,
    s: String,
}

#[derive(Epserde, Debug, PartialEq)]
struct FullCopy<A, B> {
    small: A,
    #[epserde(force_full_copy)]
    large: B,
}

#[derive(Epserde, Debug, PartialEq)]
enum DeepEnum<A> {
    Empty,
    Tuple(u8, A),
    Named { aligned: Vec<Aligned> },
}

#[test]
fn test_derived() -> Result<()> {
    let aligned = Aligned([1; 32]);
    check(aligned, 32, true)?;
    check(vec![aligned], 32, true)?;
    check(vec![ZeroEnum::A(1), ZeroEnum::B([1; 8])], 8, true)?;
    check(Unit, 1, false)?;
    let s = || "a".to_string();
    check(
        Deep {
            a: vec![1_u8],
            s: s(),
            n: [1; 3],
        },
        2,
        true,
    )?;
    check(
        Deep {
            a: vec![aligned],
            s: s(),
            n: [1; 3],
        },
        32,
        true,
    )?;
    // Primitive types in deep-copy types are copied
    check(
        Deep {
            a: 1_u128,
            s: s(),
            n: [1; 3],
        },
        2,
        true,
    )?;
    check(
        Prims {
            a: 1,
            b: 2,
            c: 'a',
            s: s(),
        },
        1,
        false,
    )?;
    check(
        FullCopy {
            small: s(),
            large: 1_u128,
        },
        1,
        false,
    )?;
    let inner = Deep {
        a: vec![aligned],
        s: s(),
        n: [1; 3],
    };
    check(
        Deep {
            a: vec![inner],
            s: s(),
            n: [1; 3],
        },
        32,
        true,
    )?;
    check(
        FullCopy {
            small: vec![1_u8],
            large: vec![aligned],
        },
        32,
        true,
    )?;
    // The alignment does not depend on the variant
    check(DeepEnum::<u8>::Empty, 32, false)?;
    check(DeepEnum::Tuple(1, vec![1_u8]), 32, false)?;
    check(
        DeepEnum::<u8>::Named {
            aligned: vec![aligned],
        },
        32,
        true,
    )
}

struct HandWritten(#[allow(dead_code)] Vec<u128>);

impl DeserInner for HandWritten {
    type DeserType<'a> = Self;
    epserde::check_covariance!();
    unsafe fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Err(deser::Error::ReadError)
    }
    unsafe fn _deser_eps_inner<'a>(_backend: &mut SliceWithPos<'a>) -> deser::Result<Self> {
        Err(deser::Error::ReadError)
    }
}

#[test]
fn test_default() {
    assert_eq!(HandWritten::eps_align_of(), align_of::<HandWritten>());
}

// Alignments larger than that of the blocks allocated by the methods loading
// data into memory (64 bytes), and than the size of a page

#[cfg(feature = "std")]
#[derive(Epserde, Clone, Copy, Debug, PartialEq)]
#[epserde(zero_copy)]
#[repr(C, align(256))]
struct Large([u8; 256]);

// Miri takes a long time on this amount of data
#[cfg(all(feature = "std", not(miri)))]
#[derive(Epserde, Clone, Copy, Debug, PartialEq)]
#[epserde(zero_copy)]
#[repr(C, align(131072))]
struct Huge([u8; 131072]);

/// Loads a value several times with all methods allocating memory.
#[cfg(feature = "std")]
fn check_load<T>(name: &str, value: &T) -> Result<()>
where
    T: Serialize + Deserialize + PartialEq + core::fmt::Debug + 'static,
    for<'a> DeserType<'a, T>: PartialEq<T> + core::fmt::Debug,
{
    let file = std::env::temp_dir().join(format!("epserde_align_{name}_{}", std::process::id()));
    // SAFETY: the types of the tests have standard or derived implementations
    unsafe { value.store_unchecked(&file)? };
    let data = std::fs::read(&file)?;

    // Keeping the instances forces the allocator to return different addresses
    let mut cases = vec![];
    let mut spacers = vec![];
    for i in 0..8 {
        // SAFETY: the data has been just serialized
        unsafe {
            cases.push(T::load_mem_unchecked(&file)?);
            spacers.push(vec![0_u8; 64 * i + 1]);
            cases.push(T::read_mem_unchecked(data.as_slice(), data.len())?);
            #[cfg(feature = "mmap")]
            {
                cases.push(T::load_mmap_unchecked(&file, Flags::empty())?);
                let len = data.len();
                cases.push(T::read_mmap_unchecked(
                    data.as_slice(),
                    len,
                    Flags::empty(),
                )?);
            }
        }
    }
    for case in &cases {
        assert_eq!(case.uncase(), value);
    }
    std::fs::remove_file(&file)?;
    Ok(())
}

#[cfg(feature = "std")]
#[test]
fn test_load() -> Result<()> {
    check_load("u8", &vec![1_u8, 2, 3])?;
    check_load("u128", &vec![1_u128, 2, 3])?;
    check_load("large", &vec![Large([1; 256]); 3])
}

#[cfg(all(feature = "std", not(miri)))]
#[test]
fn test_load_huge() -> Result<()> {
    check_load("huge", &vec![Huge([1; 131072]), Huge([2; 131072])])
}
