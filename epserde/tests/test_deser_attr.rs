/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The attribute `#[epserde(deser(...))]`, which selects the kinds of
//! deserialization that the derive implements.

#![cfg(feature = "derive")]

use anyhow::Result;
use epserde::prelude::*;

/// Without the attribute this is the error of tests/fail/seq_param_not_deep.rs.
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(deser(full))]
struct SeqParam<A: ZeroCopy> {
    payload: Vec<A>,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(deser(eps))]
struct MapOnly<T> {
    data: T,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(deser(full, eps))]
struct Explicit<T> {
    data: T,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Holder<T> {
    data: T,
    len: usize,
}

// A type supporting full-copy deserialization only is read in full by the
// ε-copy deserialization of a type containing it in a full-copy field
#[derive(Epserde, Debug, PartialEq, Clone)]
struct Outer {
    inner: SeqParam<u64>,
    more: Vec<u8>,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(deser(full))]
enum FullEnum<A: ZeroCopy> {
    Seq(Vec<A>),
    Len { len: usize },
}

#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(deser(eps))]
enum EpsEnum<T> {
    Data(T),
    Len { len: usize },
}

fn full<T: DeserializeFull>() {}
fn eps<T: DeserializeEps>() {}
fn both<T: Deserialize>() {}

/// Serializes a value into a new aligned cursor.
fn ser<T: Serialize>(value: &T) -> Result<AlignedCursor<Aligned64>> {
    let mut cursor = <AlignedCursor<Aligned64>>::new();
    value.serialize(&mut cursor)?;
    Ok(cursor)
}

#[test]
fn test_deser_full() -> Result<()> {
    full::<SeqParam<u64>>();
    full::<Vec<SeqParam<u64>>>();
    let value = SeqParam {
        payload: vec![1_u64, 2, 3],
    };
    let cursor = ser(&value)?;
    assert_eq!(
        SeqParam::<u64>::deserialize_full(&mut cursor.as_bytes())?,
        value
    );
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { SeqParam::<u64>::deserialize_full_unchecked(&mut cursor.as_bytes()) }?,
        value
    );

    let values = vec![value.clone(), SeqParam { payload: vec![] }];
    let cursor = ser(&values)?;
    assert_eq!(
        <Vec<SeqParam<u64>>>::deserialize_full(&mut cursor.as_bytes())?,
        values
    );
    Ok(())
}

#[test]
fn test_deser_eps() -> Result<()> {
    eps::<MapOnly<Vec<u64>>>();
    eps::<Holder<MapOnly<Vec<u64>>>>();
    let value = MapOnly {
        data: vec![1_u64, 2, 3],
    };
    let cursor = ser(&value)?;
    let eps: MapOnly<&[u64]> = <MapOnly<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data, value.data);
    // SAFETY: the data comes from a correct serialization
    let eps = unsafe { <MapOnly<Vec<u64>>>::deserialize_eps_unchecked(cursor.as_bytes()) }?;
    assert_eq!(eps.data, value.data);

    let value = Holder {
        data: value,
        len: 3,
    };
    let cursor = ser(&value)?;
    let eps = <Holder<MapOnly<Vec<u64>>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data.data, value.data.data);
    assert_eq!(eps.len, value.len);

    let bytes = cursor.as_bytes();
    let mem_case = <Holder<MapOnly<Vec<u64>>>>::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(mem_case.uncase().data.data, value.data.data);
    Ok(())
}

#[test]
fn test_deser_both() -> Result<()> {
    both::<Explicit<Vec<u64>>>();
    let value = Explicit {
        data: vec![1_u64, 2, 3],
    };
    let cursor = ser(&value)?;
    assert_eq!(
        <Explicit<Vec<u64>>>::deserialize_full(&mut cursor.as_bytes())?,
        value
    );
    let eps = <Explicit<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data, value.data);
    Ok(())
}

#[test]
fn test_full_only_in_full_copy_field() -> Result<()> {
    both::<Outer>();
    let value = Outer {
        inner: SeqParam {
            payload: vec![1_u64, 2],
        },
        more: vec![3, 4],
    };
    let cursor = ser(&value)?;
    assert_eq!(Outer::deserialize_full(&mut cursor.as_bytes())?, value);
    assert_eq!(Outer::deserialize_eps(cursor.as_bytes())?, value);
    Ok(())
}

#[test]
fn test_deser_enums() -> Result<()> {
    full::<FullEnum<u32>>();
    eps::<EpsEnum<Vec<u32>>>();
    for value in [FullEnum::Seq(vec![1_u32, 2]), FullEnum::Len { len: 2 }] {
        let cursor = ser(&value)?;
        assert_eq!(
            <FullEnum<u32>>::deserialize_full(&mut cursor.as_bytes())?,
            value
        );
    }
    let cursor = ser(&EpsEnum::Data(vec![1_u32, 2]))?;
    assert!(matches!(
        <EpsEnum<Vec<u32>>>::deserialize_eps(cursor.as_bytes())?,
        EpsEnum::Data(data) if data == [1, 2]
    ));
    let cursor = ser(&EpsEnum::<Vec<u32>>::Len { len: 2 })?;
    assert!(matches!(
        <EpsEnum<Vec<u32>>>::deserialize_eps(cursor.as_bytes())?,
        EpsEnum::Len { len: 2 }
    ));
    Ok(())
}

/// Returns the type hash and the alignment hash of a type.
fn hashes<T: TypeHash + AlignHash>() -> ([u8; 32], [u8; 32]) {
    let mut type_hasher = CryptoHasher::new();
    T::type_hash(&mut type_hasher);
    let mut align_hasher = CryptoHasher::new();
    T::align_hash(&mut align_hasher, &mut 0);
    (type_hasher.finalize(), align_hasher.finalize())
}

// The attribute does not change the hashes, so the data written by a type is
// read by the same type with another choice of kinds; the types are local to
// functions, so they have the same name and module path
#[test]
fn test_attribute_does_not_change_hashes() {
    fn default_kinds() -> ([u8; 32], [u8; 32]) {
        #[allow(dead_code)]
        #[derive(Epserde)]
        struct Data<T> {
            data: T,
        }
        hashes::<Data<Vec<u64>>>()
    }
    fn full_only() -> ([u8; 32], [u8; 32]) {
        #[allow(dead_code)]
        #[derive(Epserde)]
        #[epserde(deser(full))]
        struct Data<T> {
            data: T,
        }
        hashes::<Data<Vec<u64>>>()
    }
    fn eps_only() -> ([u8; 32], [u8; 32]) {
        #[allow(dead_code)]
        #[derive(Epserde)]
        #[epserde(deser(eps))]
        struct Data<T> {
            data: T,
        }
        hashes::<Data<Vec<u64>>>()
    }
    assert_eq!(full_only(), default_kinds());
    assert_eq!(eps_only(), default_kinds());
}
