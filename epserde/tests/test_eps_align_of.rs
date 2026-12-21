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

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Block([u8; 64]);

/// Returns whether a value can be ε-copy deserialized from memory that is
/// aligned to a given power of two, but not to the next one.
fn deser_at<T: Serialize + Deserialize>(value: &T, align: usize) -> Result<bool> {
    let mut cursor = <AlignedCursor>::new();
    value.serialize(&mut cursor)?;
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
    let unchecked = match typed(unsafe { T::deserialize_eps_unchecked(data) }) {
        Ok(_) => true,
        Err(deser::Error::AlignmentError) => false,
        Err(e) => return Err(e.into()),
    };
    // The safe method accepts exactly the same addresses
    let checked = match typed(T::deserialize_eps(data)) {
        Ok(_) => true,
        Err(deser::Error::AlignmentError) => false,
        Err(e) => return Err(e.into()),
    };
    assert_eq!(checked, unchecked, "{}", core::any::type_name::<T>());
    Ok(unchecked)
}

/// Checks that the alignment of a type is the expected one, that it is
/// sufficient, and, if `tight` is true, that it is necessary.
fn check<T: Serialize + Deserialize>(value: T, expected: usize, tight: bool) -> Result<()> {
    let name = core::any::type_name::<T>();
    let align = T::EPS_ALIGN_OF;
    assert_eq!(align, expected, "{name}");
    assert!(align.is_power_of_two(), "{name}");
    assert!(deser_at(&value, align)?, "{name}");
    // The alignment is computed using the alignment of the padding, which is 8
    // for u64, also where the alignment of u64 is 4 (e.g., 32-bit x86)
    if tight && (align != 8 || align_of::<u64>() == 8) {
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
    // Zero-sized types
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
    // Only the field a is ε-copy: the fields s and n are copied
    check(
        Deep {
            a: vec![1_u8],
            s: s(),
            n: [1; 3],
        },
        1,
        false,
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
        1,
        false,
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
    // A field marked force_full_copy is copied
    check(
        FullCopy {
            small: vec![1_u8],
            large: vec![aligned],
        },
        1,
        false,
    )?;
    check(
        FullCopy {
            small: vec![aligned],
            large: vec![1_u8],
        },
        32,
        true,
    )?;
    // The only ε-copy field of the enum is the second one of Tuple: the
    // field of Named is copied
    check(DeepEnum::<u8>::Empty, 1, false)?;
    check(DeepEnum::Tuple(1, vec![1_u8]), 1, false)?;
    check(
        DeepEnum::<u8>::Named {
            aligned: vec![aligned],
        },
        1,
        false,
    )?;
    // The alignment does not depend on the variant
    check(DeepEnum::<Vec<Aligned>>::Empty, 32, false)?;
    check(DeepEnum::Tuple(1, vec![aligned]), 32, true)?;
    check(
        DeepEnum::<Vec<Aligned>>::Named {
            aligned: vec![aligned],
        },
        32,
        false,
    )
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct AllFullCopy {
    v: Vec<u64>,
    w: Vec<[u32; 2]>,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct OneEpsCopy<T> {
    v: T,
    w: Vec<u64>,
}

#[test]
fn test_full_copy_fields_at_any_address() -> Result<()> {
    let value = AllFullCopy {
        v: vec![1, 2, 3],
        w: vec![[4, 5]],
    };
    // The fields are copied, so no address is unsuitable
    check(value.clone(), 1, false)?;
    for align in [1, 2, 4] {
        assert!(deser_at(&value, align)?, "{align}");
    }
    Ok(())
}

#[test]
fn test_eps_copy_field_remains_tight() -> Result<()> {
    // The alignment comes from the referenced field only: the full-copy
    // field would need 8
    check(
        OneEpsCopy {
            v: vec![1_u32, 2],
            w: vec![3_u64],
        },
        4,
        true,
    )
}

// The alignments are usable in constant expressions
const _: () = assert!(<Vec<u64> as DeserEpsInner>::EPS_ALIGN_OF == 8);
const _: () = assert!(<u64 as PadTo>::PAD_TO == 8);

// Alignments larger than those guaranteed by allocators without an explicit
// request, and than the size of a page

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
    value.store(&file)?;
    let data = std::fs::read(&file)?;

    // Keeping the instances forces the allocator to return different addresses
    let mut cases = vec![];
    let mut spacers = vec![];
    for i in 0..8 {
        // SAFETY: the data has been just serialized
        unsafe {
            cases.push(T::load_mem_unchecked(&file)?);
            spacers.push(vec![0_u8; 64 * i + 1]);
            cases.push(T::read_mem_unchecked(&mut data.as_slice(), data.len())?);
            #[cfg(feature = "mmap")]
            {
                cases.push(T::load_mmap_unchecked(&file, Flags::empty())?);
                let len = data.len();
                cases.push(T::read_mmap_unchecked(
                    &mut data.as_slice(),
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

/// A zero-copy type with alignment 16 whose hand-written implementations declare
/// another alignment.
mod declared {
    use core::hash::Hash;
    use epserde::deser::helpers::{deser_eps_zero, deser_full_zero};
    use epserde::prelude::*;
    use epserde::ser::WriteWithNames;
    use epserde::ser::helpers::ser_zero;
    use epserde::traits::Zero;

    #[repr(C, align(16))]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Declared<const ALIGN: usize>(pub [u8; 16]);

    impl<const ALIGN: usize> CopyType for Declared<ALIGN> {
        type Copy = Zero;
    }

    // SAFETY: the type is repr(C), and it contains an array of bytes whose
    // size is the alignment of the type
    unsafe impl<const ALIGN: usize> ZeroCopy for Declared<ALIGN> {
        const ANY_BITS: bool = true;

        fn is_valid_bits(_bytes: &[u8]) -> bool {
            true
        }

        const NO_PADDING_BYTES: bool = true;

        fn clear_padding_bytes(&self, _bytes: &mut [core::mem::MaybeUninit<u8>]) {}
    }

    impl<const ALIGN: usize> TypeHash for Declared<ALIGN> {
        fn type_hash(hasher: &mut impl core::hash::Hasher) {
            "Declared".hash(hasher);
        }
    }

    impl<const ALIGN: usize> AlignHash for Declared<ALIGN> {
        fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
    }

    impl<const ALIGN: usize> PadTo for Declared<ALIGN> {
        const PAD_TO: usize = ALIGN;
    }

    impl<const ALIGN: usize> SerInner for Declared<ALIGN> {
        type SerType = Self;
        const IS_ZERO_COPY: bool = true;
        epserde::chain_constants!();

        fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
            ser_zero(backend, self)
        }
    }

    impl<const ALIGN: usize> Deser for Declared<ALIGN> {
        type Type<'a> = &'a Self;
        epserde::check_covariance!();
    }

    impl<const ALIGN: usize> DeserFullInner for Declared<ALIGN> {
        fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
            deser_full_zero(backend)
        }
    }

    impl<const ALIGN: usize> DeserEpsInner for Declared<ALIGN> {
        const EPS_ALIGN_OF: usize = ALIGN;

        fn _deser_eps_inner<'a, const CHECKED: bool>(
            backend: &mut SliceWithPos<'a, CHECKED>,
        ) -> deser::Result<Self::Type<'a>> {
            deser_eps_zero(backend)
        }
    }
}

/// Deserializes with a safe and an unsafe method the given data at all
/// addresses modulo 32, and returns the number of addresses at which the
/// two methods succeed; at the other addresses, they must return an
/// alignment error.
fn count_successes<T: Deserialize, U: PartialEq + core::fmt::Debug>(
    data: &[u8],
    expected: &U,
) -> Result<usize>
where
    for<'a> DeserType<'a, T>: PartialEq<U> + core::fmt::Debug,
{
    let mut mem = vec![Block([0; 64]); data.len().div_ceil(64) + 1];
    // SAFETY: a Block is an array of bytes
    let mem: &mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(mem.as_mut_ptr().cast(), mem.len() * 64) };
    let mut successes = 0;
    for start in 0..32 {
        mem[start..start + data.len()].copy_from_slice(data);
        let data = &mem[start..start + data.len()];
        let checked = typed(T::deserialize_eps(data));
        // SAFETY: the data has been just serialized
        let unchecked = typed(unsafe { T::deserialize_eps_unchecked(data) });
        match (checked, unchecked) {
            (Ok(checked), Ok(unchecked)) => {
                assert_eq!(&checked, expected);
                assert_eq!(&unchecked, expected);
                successes += 1;
            }
            (Err(deser::Error::AlignmentError), Err(deser::Error::AlignmentError)) => {}
            (checked, unchecked) => panic!("{start}: {checked:?}, {unchecked:?}"),
        }
    }
    Ok(successes)
}

// Alignments are provided by safe code, so no reference to misaligned data
// can be created when they are too small: the address of the data is tested
// where the reference is created
#[test]
fn test_too_small_alignment_is_detected() -> Result<()> {
    check_declared::<1>()
}

// The address of the data must be a multiple of the alignment of the type, and
// not of the alignment used to pad the data, which is sufficient: on some
// architectures the latter is larger than the former also for standard types
// (e.g., u64 on 32-bit x86)
#[test]
fn test_larger_padding_is_not_required() -> Result<()> {
    check_declared::<32>()
}

/// Checks that values of type `Declared<ALIGN>` can be deserialized exactly at
/// the two addresses, of those tested, that are multiples of 16.
fn check_declared<const ALIGN: usize>() -> Result<()> {
    use declared::Declared;
    assert_eq!(<Declared<ALIGN>>::EPS_ALIGN_OF, ALIGN);
    assert_eq!(align_of::<Declared<ALIGN>>(), 16);

    let value = Declared::<ALIGN>(core::array::from_fn(|i| i as u8));
    let mut data = vec![];
    value.serialize(&mut data)?;
    assert_eq!(count_successes::<Declared<ALIGN>, _>(&data, &&value)?, 2);

    let values = vec![value; 3];
    let mut data = vec![];
    values.serialize(&mut data)?;
    assert_eq!(
        count_successes::<Vec<Declared<ALIGN>>, _>(&data, &values)?,
        2
    );

    let array = [value; 2];
    let mut data = vec![];
    array.serialize(&mut data)?;
    assert_eq!(
        count_successes::<[Declared<ALIGN>; 2], _>(&data, &&array)?,
        2
    );
    Ok(())
}
