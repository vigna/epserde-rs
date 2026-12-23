/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Derived types with lifetime parameters and fields that are references.

#![cfg(feature = "derive")]

use anyhow::Result;
use core::marker::PhantomData;
use epserde::TypeInfo;
use epserde::deser;
use epserde::prelude::*;

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
struct View<'a> {
    data: &'a [u8],
    name: &'a str,
    len: usize,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
struct Outer<'a> {
    inner: View<'a>,
    more: &'a [u64],
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct WithParam<'a, T> {
    data: &'a [u8],
    value: T,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
enum Choice<'a> {
    Bytes(&'a [u8]),
    Name { name: &'a str },
    None,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Marker<'a>(usize, PhantomData<&'a ()>);

// A type containing just a lifetime in a PhantomData
#[derive(Epserde, Debug, PartialEq, Clone)]
struct Data<'a>(PhantomData<&'a ()>);

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Holder<T> {
    data: T,
    len: usize,
}

// A slice of a type parameter; the parameter is not replaceable, as it occurs
// in a reference only
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(full_copy(T))]
struct ViewOf<'a, T: ZeroCopy> {
    data: &'a [T],
}

// A type parameter occurring both inside a reference and as the type of a
// field: it must be declared full-copy, or the field must be marked
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(full_copy(T))]
struct SliceAndValue<'a, T: ZeroCopy> {
    data: &'a [T],
    value: T,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct SliceAndMarkedValue<'a, T: ZeroCopy> {
    data: &'a [T],
    #[epserde(force_full_copy)]
    value: T,
}

// The reference is in the type of the field
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(full_copy(T))]
struct NestedSlice<'a, T: ZeroCopy> {
    inner: SliceAndValue<'a, T>,
}

// An occurrence inside a reference in a PhantomData is not a conflict
#[derive(Epserde, Debug, PartialEq, Clone)]
struct PhantomRef<'a, T: 'a> {
    marker: PhantomData<&'a T>,
    value: T,
}

// A parameter bounded by a lifetime parameter
#[derive(Epserde, Debug, PartialEq, Clone)]
struct WithBound<'a, T: 'a> {
    data: &'a [u8],
    value: T,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct TwoLifetimes<'a, 'b> {
    first: &'a [u8],
    second: &'b str,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Header {
    version: u32,
    valid: bool,
    len: u64,
}

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Empty {}

// References to zero-copy values
#[derive(Epserde, Debug, PartialEq, Clone)]
struct WithHeader<'a> {
    flag: bool,
    header: &'a Header,
    empty: &'a Empty,
    pair: Option<&'a (u16, u16)>,
    data: &'a [u64],
}

// A reference to a type parameter; the bound excludes the zero-copy types that
// are deserialized by value, such as primitive types
#[derive(Epserde, Debug, PartialEq, Clone)]
struct RefOf<'a, T: for<'b> ZeroCopy<Type<'b> = &'b T>> {
    value: &'a T,
}

// The lifetime parameter occurs in a full-copy field only, so the
// deserialization type does not replace it
#[derive(Epserde, Debug, PartialEq, Clone)]
struct FullCopyMarker<'a> {
    len: usize,
    #[epserde(force_full_copy)]
    marker: PhantomData<&'a ()>,
}

// The assertions are checked where the type is defined
#[derive(Epserde, Debug, PartialEq, Clone)]
#[epserde(no_padding, no_bit_scan, no_utf8_scan)]
struct Asserted<'a> {
    data: &'a [u8],
    more: Vec<u32>,
}

fn eps<T: DeserializeEps>() {}
fn full<T: DeserializeFull>() {}

/// Serializes a value into a new aligned cursor.
fn ser<T: Serialize>(value: &T) -> Result<AlignedCursor<Aligned64>> {
    let mut cursor = <AlignedCursor<Aligned64>>::new();
    value.serialize(&mut cursor)?;
    Ok(cursor)
}

fn view() -> View<'static> {
    View {
        data: &[1, 2, 3],
        name: "view",
        len: 3,
    }
}

#[test]
fn test_view() -> Result<()> {
    eps::<View>();
    let cursor = ser(&view())?;
    assert_eq!(View::deserialize_eps(cursor.as_bytes())?, view());
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { View::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        view()
    );
    Ok(())
}

#[test]
fn test_nested_view() -> Result<()> {
    eps::<Outer>();
    let value = Outer {
        inner: view(),
        more: &[4, 5],
    };
    let cursor = ser(&value)?;
    assert_eq!(Outer::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { Outer::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    Ok(())
}

#[test]
fn test_view_with_param() -> Result<()> {
    eps::<WithParam<Vec<u64>>>();
    eps::<WithParam<&str>>();
    eps::<WithParam<View>>();

    // The parameter is replaced by its deserialization type
    let value = WithParam {
        data: &[1, 2],
        value: vec![3_u64, 4],
    };
    let cursor = ser(&value)?;
    let eps: WithParam<&[u64]> = <WithParam<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data, value.data);
    assert_eq!(eps.value, value.value);
    // SAFETY: the data comes from a correct serialization
    let eps = unsafe { <WithParam<Vec<u64>>>::deserialize_eps_unchecked(cursor.as_bytes()) }?;
    assert_eq!(eps.data, value.data);
    assert_eq!(eps.value, value.value);

    let value = WithParam {
        data: &[1, 2],
        value: "value",
    };
    let cursor = ser(&value)?;
    assert_eq!(
        <WithParam<&str>>::deserialize_eps(cursor.as_bytes())?,
        value
    );
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <WithParam<&str>>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );

    let value = WithParam {
        data: &[1, 2],
        value: view(),
    };
    let cursor = ser(&value)?;
    assert_eq!(
        <WithParam<View>>::deserialize_eps(cursor.as_bytes())?,
        value
    );
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <WithParam<View>>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    Ok(())
}

#[test]
fn test_enum_with_refs() -> Result<()> {
    eps::<Choice>();
    for value in [
        Choice::Bytes(&[1, 2, 3]),
        Choice::Name { name: "name" },
        Choice::None,
    ] {
        let cursor = ser(&value)?;
        assert_eq!(Choice::deserialize_eps(cursor.as_bytes())?, value);
        assert_eq!(
            // SAFETY: the data comes from a correct serialization
            unsafe { Choice::deserialize_eps_unchecked(cursor.as_bytes()) }?,
            value
        );
    }
    Ok(())
}

#[test]
fn test_marker() -> Result<()> {
    eps::<Marker>();
    eps::<Data>();
    let value = Marker(7, PhantomData);
    let cursor = ser(&value)?;
    assert_eq!(Marker::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { Marker::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    let value = Data(PhantomData);
    let cursor = ser(&value)?;
    assert_eq!(Data::deserialize_eps(cursor.as_bytes())?, value);
    Ok(())
}

#[test]
fn test_slice_of_param() -> Result<()> {
    eps::<ViewOf<u32>>();
    let value = ViewOf {
        data: &[1_u32, 2, 3][..],
    };
    let cursor = ser(&value)?;
    assert_eq!(<ViewOf<u32>>::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <ViewOf<u32>>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    assert_eq!(<ViewOf<u32>>::EPS_ALIGN_OF, 4);
    Ok(())
}

#[test]
fn test_param_in_ref_and_field() -> Result<()> {
    // Header is ε-copy deserialized as a reference
    let header = Header {
        version: 1,
        valid: true,
        len: 2,
    };
    let headers = [header, header];

    let value = SliceAndValue {
        data: &headers[..],
        value: header,
    };
    let cursor = ser(&value)?;
    let eps: SliceAndValue<Header> = <SliceAndValue<Header>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, value);

    let marked = SliceAndMarkedValue {
        data: &headers[..],
        value: header,
    };
    let cursor = ser(&marked)?;
    let eps: SliceAndMarkedValue<Header> =
        <SliceAndMarkedValue<Header>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, marked);

    let nested = NestedSlice { inner: value };
    let cursor = ser(&nested)?;
    let eps: NestedSlice<Header> = <NestedSlice<Header>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, nested);

    let phantom = PhantomRef {
        marker: PhantomData,
        value: vec![1_u64, 2],
    };
    let cursor = ser(&phantom)?;
    let eps: PhantomRef<&[u64]> = <PhantomRef<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.value, phantom.value);
    Ok(())
}

#[test]
fn test_bounded_param() -> Result<()> {
    eps::<WithBound<Vec<u64>>>();
    let value = WithBound {
        data: &[1, 2],
        value: vec![3_u64, 4],
    };
    let cursor = ser(&value)?;
    let eps: WithBound<&[u64]> = <WithBound<Vec<u64>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data, value.data);
    assert_eq!(eps.value, value.value);
    Ok(())
}

#[test]
fn test_two_lifetimes() -> Result<()> {
    eps::<TwoLifetimes>();
    let value = TwoLifetimes {
        first: &[1, 2],
        second: "second",
    };
    let cursor = ser(&value)?;
    assert_eq!(TwoLifetimes::deserialize_eps(cursor.as_bytes())?, value);
    Ok(())
}

const HEADER: Header = Header {
    version: 1,
    valid: true,
    len: 2,
};

#[test]
fn test_refs_to_values() -> Result<()> {
    eps::<WithHeader>();
    let value = WithHeader {
        flag: true,
        header: &HEADER,
        empty: &Empty {},
        pair: Some(&(3, 4)),
        data: &[5, 6],
    };
    let cursor = ser(&value)?;
    assert_eq!(WithHeader::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { WithHeader::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    let bytes = cursor.as_bytes();
    let mem_case = WithHeader::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(*mem_case.uncase(), value);
    Ok(())
}

#[test]
fn test_ref_to_param() -> Result<()> {
    eps::<RefOf<Header>>();
    let value = RefOf { value: &HEADER };
    let cursor = ser(&value)?;
    assert_eq!(<RefOf<Header>>::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(<RefOf<Header>>::EPS_ALIGN_OF, Header::EPS_ALIGN_OF);
    Ok(())
}

// A type parameter can be instantiated with a value and with a reference to it
#[test]
fn test_value_and_ref_as_param() -> Result<()> {
    let cursor = ser(&WithParam {
        data: &[1],
        value: HEADER,
    })?;
    let by_value = <WithParam<Header>>::deserialize_eps(cursor.as_bytes())?;
    let by_ref = <WithParam<&Header>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(by_value, by_ref);
    assert_eq!(by_ref.value, &HEADER);
    let cursor = ser(&WithParam {
        data: &[1],
        value: &HEADER,
    })?;
    assert_eq!(
        <WithParam<Header>>::deserialize_eps(cursor.as_bytes())?,
        by_ref
    );
    Ok(())
}

#[test]
fn test_lifetime_in_full_copy_field() -> Result<()> {
    // The type contains no reference, so it supports both kinds
    eps::<FullCopyMarker>();
    full::<FullCopyMarker>();
    let value = FullCopyMarker {
        len: 3,
        marker: PhantomData,
    };
    let cursor = ser(&value)?;
    assert_eq!(FullCopyMarker::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        FullCopyMarker::deserialize_full(&mut cursor.as_bytes())?,
        value
    );
    Ok(())
}

#[test]
fn test_assertions_with_lifetimes() -> Result<()> {
    let value = Asserted {
        data: &[1, 2],
        more: vec![3, 4],
    };
    let cursor = ser(&value)?;
    assert_eq!(Asserted::deserialize_eps(cursor.as_bytes())?, value);
    Ok(())
}

#[test]
fn test_vec_of_views() -> Result<()> {
    eps::<Vec<View>>();
    let value = vec![
        view(),
        View {
            data: &[],
            name: "",
            len: 0,
        },
    ];
    let cursor = ser(&value)?;
    assert_eq!(<Vec<View>>::deserialize_eps(cursor.as_bytes())?, value);
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <Vec<View>>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        value
    );
    Ok(())
}

#[test]
fn test_view_in_memory() -> Result<()> {
    let cursor = ser(&view())?;
    let bytes = cursor.as_bytes();
    let mem_case = View::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(*mem_case.uncase(), view());
    #[cfg(feature = "mmap")]
    {
        let mem_case = View::read_mmap(&mut &bytes[..], bytes.len(), Flags::empty())?;
        assert_eq!(*mem_case.uncase(), view());
    }
    Ok(())
}

#[test]
fn test_alignment_of_views() -> Result<()> {
    // Bytes and strings are referenced at any address
    assert_eq!(View::EPS_ALIGN_OF, 1);
    assert_eq!(Outer::EPS_ALIGN_OF, 8);

    let value = Outer {
        inner: view(),
        more: &[4, 5],
    };
    let cursor = ser(&value)?;
    // The data starts at an address that is a multiple of 2 and not of 4 (on
    // 32-bit x86 the alignment of u64 is 4)
    let mut bytes = vec![0; 2];
    bytes.extend_from_slice(cursor.as_bytes());
    let cursor = <AlignedCursor<Aligned64>>::from_slice(&bytes);
    assert!(matches!(
        typed(Outer::deserialize_eps(&cursor.as_bytes()[2..])),
        Err(deser::Error::AlignmentError)
    ));
    // The view contains no data with alignment requirements
    let cursor = ser(&view())?;
    let mut bytes = vec![0; 3];
    bytes.extend_from_slice(cursor.as_bytes());
    let cursor = <AlignedCursor<Aligned64>>::from_slice(&bytes);
    assert_eq!(View::deserialize_eps(&cursor.as_bytes()[3..])?, view());
    Ok(())
}

// The data written by a type with a reference is the data written by the same
// type with the owning type
#[test]
fn test_same_data_through_owning_type() -> Result<()> {
    let value = Holder {
        data: &b"abc"[..],
        len: 3,
    };
    let cursor = ser(&value)?;
    let full = <Holder<Vec<u8>>>::deserialize_full(&mut cursor.as_bytes())?;
    assert_eq!(full.data, value.data);
    assert_eq!(full.len, value.len);
    assert_eq!(<Holder<&[u8]>>::deserialize_eps(cursor.as_bytes())?, value);

    let value = Holder {
        data: vec![1_u8],
        len: 1,
    };
    let cursor = ser(&value)?;
    let eps = <Holder<&[u8]>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.data, value.data);
    assert_eq!(eps.len, value.len);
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

// The hashes do not depend on the names of the lifetime parameters; the type
// is local to a function, so it has the same name and module path of the
// one above
#[test]
fn test_hash_independent_of_lifetime_names() {
    fn other_names() -> ([u8; 32], [u8; 32]) {
        #[allow(dead_code)]
        #[derive(Epserde)]
        struct View<'b> {
            data: &'b [u8],
            name: &'b str,
            len: usize,
        }
        hashes::<View>()
    }
    assert_eq!(other_names(), hashes::<View>());
    // The hashes are those of the type, as the serialization type is the type
    assert_eq!(hashes::<<View as SerInner>::SerType>(), hashes::<View>());
}

// The derive of the type hashes accepts lifetime parameters, too
#[test]
fn test_type_info_with_lifetime() {
    fn type_info() -> ([u8; 32], [u8; 32]) {
        #[allow(dead_code)]
        #[derive(TypeInfo)]
        struct View<'a> {
            data: &'a [u8],
            name: &'a str,
            len: usize,
        }
        hashes::<View>()
    }
    assert_eq!(type_info(), hashes::<View>());
}

/// Calls the given function on every modification of a byte of the data, and
/// on every truncation of the data.
///
/// Under Miri, where each call takes seconds, the bytes are the last twenty,
/// and each is modified to a few values.
fn for_each_mutation(data: &[u8], mut f: impl FnMut(&[u8])) {
    let in_scope = |pos: usize| !cfg!(miri) || data.len() - pos <= 20;
    let mut cursor = <AlignedCursor<Aligned64>>::from_slice(data);
    for (pos, &original) in data.iter().enumerate() {
        if !in_scope(pos) {
            continue;
        }
        for value in 0..=u8::MAX {
            if cfg!(miri) && !matches!(value, 0 | 1 | 0xFF) {
                continue;
            }
            cursor.as_bytes_mut()[pos] = value;
            f(cursor.as_bytes());
        }
        cursor.as_bytes_mut()[pos] = original;
    }
    for len in 0..data.len() {
        if in_scope(len) {
            f(&cursor.as_bytes()[..len]);
        }
    }
}

// Whatever the input, deserialization returns a valid value or an error
#[test]
fn test_every_mutation_is_an_error_or_a_value() -> Result<()> {
    let cursor = ser(&view())?;
    let mut oks = 0;
    for_each_mutation(cursor.as_bytes(), |bytes| {
        if let Ok(view) = View::deserialize_eps(bytes) {
            oks += 1;
            assert!(core::str::from_utf8(view.name.as_bytes()).is_ok());
            // The data is inside the input
            let range = bytes.as_ptr_range();
            assert!(view.data.is_empty() || range.contains(&view.data.as_ptr()));
            assert!(view.data.len() <= bytes.len());
        }
    });
    // At least the modifications of the last byte, which is part of the
    // field len
    assert!(oks >= 3);
    Ok(())
}
