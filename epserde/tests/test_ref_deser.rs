/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! ε-copy deserialization of references to slices of zero-copy values, of
//! references to strings, and of references to zero-copy values.

use anyhow::Result;
use epserde::deser;
use epserde::prelude::*;

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

/// Serializes a value into a new aligned cursor.
fn ser<T: Serialize>(value: &T) -> Result<AlignedCursor<Aligned64>> {
    let mut cursor = <AlignedCursor<Aligned64>>::new();
    value.serialize(&mut cursor)?;
    Ok(cursor)
}

#[test]
fn test_slice_ref() -> Result<()> {
    // Written by the owning type, read by the reference, and the other way
    let cursor = ser(&vec![1_u64, 2, 3])?;
    assert_eq!(
        <&[u64]>::deserialize_eps(cursor.as_bytes())?,
        &[1_u64, 2, 3]
    );
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <&[u64]>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        &[1_u64, 2, 3]
    );
    let cursor = ser(&&[1_u64, 2, 3][..])?;
    assert_eq!(
        <Vec<u64>>::deserialize_full(&mut cursor.as_bytes())?,
        vec![1_u64, 2, 3]
    );
    Ok(())
}

#[test]
fn test_str_ref() -> Result<()> {
    // Written by the owning type, read by the reference, and the other way
    let cursor = ser(&"ε-copy".to_string())?;
    assert_eq!(<&str>::deserialize_eps(cursor.as_bytes())?, "ε-copy");
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <&str>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        "ε-copy"
    );
    let cursor = ser(&"ε-copy")?;
    assert_eq!(String::deserialize_full(&mut cursor.as_bytes())?, "ε-copy");
    Ok(())
}

#[test]
fn test_value_ref() -> Result<()> {
    // Written by the value, read by the reference, and the other way
    let cursor = ser(&(1_u64, 2_u64))?;
    let eps: &(u64, u64) = <&(u64, u64)>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, &(1, 2));
    // The reference points to the data
    assert!(
        cursor
            .as_bytes()
            .as_ptr_range()
            .contains(&(eps as *const (u64, u64)).cast())
    );
    assert_eq!(
        // SAFETY: the data comes from a correct serialization
        unsafe { <&(u64, u64)>::deserialize_eps_unchecked(cursor.as_bytes()) }?,
        &(1, 2)
    );
    let cursor = ser(&&(1_u64, 2_u64))?;
    assert_eq!(
        <(u64, u64)>::deserialize_full(&mut cursor.as_bytes())?,
        (1, 2)
    );

    let cursor = ser(&[1_u16, 2, 3])?;
    assert_eq!(<&[u16; 3]>::deserialize_eps(cursor.as_bytes())?, &[1, 2, 3]);

    let cursor = ser(&Some([1_u16, 2, 3]))?;
    assert_eq!(
        <Option<&[u16; 3]>>::deserialize_eps(cursor.as_bytes())?,
        Some(&[1, 2, 3])
    );
    let cursor = ser(&Box::new([1_u16, 2, 3]))?;
    assert_eq!(
        *<Box<&[u16; 3]>>::deserialize_eps(cursor.as_bytes())?,
        &[1, 2, 3]
    );
    Ok(())
}

#[test]
fn test_value_ref_in_memory() -> Result<()> {
    assert_eq!(
        <&(u64, u64)>::EPS_ALIGN_OF,
        <(u64, u64) as DeserEpsInner>::EPS_ALIGN_OF
    );
    let cursor = ser(&(1_u64, 2_u64))?;
    let bytes = cursor.as_bytes();
    let mem_case = <&(u64, u64)>::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(*mem_case.uncase(), &(1, 2));
    Ok(())
}

// A reference to a value is accepted at the same addresses as the value
#[test]
fn test_value_at_any_address() -> Result<()> {
    let data = ser(&(1_u64, 2_u64))?;
    for offset in 0..16 {
        let mut bytes = vec![0; offset];
        bytes.extend_from_slice(data.as_bytes());
        let cursor = <AlignedCursor<Aligned64>>::from_slice(&bytes);
        let bytes = &cursor.as_bytes()[offset..];
        let by_ref = <&(u64, u64)>::deserialize_eps(bytes);
        assert_eq!(
            by_ref.is_ok(),
            <(u64, u64)>::deserialize_eps(bytes).is_ok(),
            "offset {offset}"
        );
        assert_eq!(by_ref.is_ok(), offset % 8 == 0, "offset {offset}");
    }
    Ok(())
}

#[test]
fn test_refs_in_standard_types() -> Result<()> {
    let cursor = ser(&Some("a".to_string()))?;
    assert_eq!(
        <Option<&str>>::deserialize_eps(cursor.as_bytes())?,
        Some("a")
    );
    let cursor = ser(&vec!["a".to_string(), "bc".to_string()])?;
    assert_eq!(
        <Vec<&str>>::deserialize_eps(cursor.as_bytes())?,
        vec!["a", "bc"]
    );
    let cursor = ser(&Box::new(vec![1_u16, 2, 3]))?;
    assert_eq!(
        *<Box<&[u16]>>::deserialize_eps(cursor.as_bytes())?,
        &[1_u16, 2, 3]
    );
    Ok(())
}

#[test]
fn test_refs_in_memory() -> Result<()> {
    let value = vec!["a".to_string(), "bc".to_string()];
    let cursor = ser(&value)?;
    let bytes = cursor.as_bytes();
    let mem_case = <Vec<&str>>::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(*mem_case.uncase(), value);

    // The memory is aligned as for the owning type
    assert_eq!(
        <&[u64]>::EPS_ALIGN_OF,
        <Vec<u64> as DeserEpsInner>::EPS_ALIGN_OF
    );
    assert_eq!(<&str>::EPS_ALIGN_OF, String::EPS_ALIGN_OF);
    let value = vec![1_u64, 2, 3];
    let cursor = ser(&value)?;
    let bytes = cursor.as_bytes();
    let mem_case = <&[u64]>::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(*mem_case.uncase(), &value[..]);
    Ok(())
}

#[test]
fn test_invalid_content() -> Result<()> {
    // The elements are the last three bytes
    let mut cursor = ser(&vec![true, false, true])?;
    let len = cursor.len();
    cursor.as_bytes_mut()[len - 2] = 2;
    assert!(matches!(
        typed(<&[bool]>::deserialize_eps(cursor.as_bytes())),
        Err(deser::Error::InvalidValue(_))
    ));

    // The string is the last three bytes; 0xFF never occurs in UTF-8
    let mut cursor = ser(&"abc")?;
    let len = cursor.len();
    cursor.as_bytes_mut()[len - 2] = 0xFF;
    assert!(matches!(
        typed(<&str>::deserialize_eps(cursor.as_bytes())),
        Err(deser::Error::InvalidUtf8(_))
    ));
    Ok(())
}

/// Calls the given function on every modification of a byte of the data, and
/// on every truncation of the data.
///
/// Under Miri, where each call takes seconds, the bytes are the last twelve
/// (the end of the length of the sequence, and its elements), and each is
/// modified to a few values.
fn for_each_mutation(data: &[u8], mut f: impl FnMut(&[u8])) {
    let in_scope = |pos: usize| !cfg!(miri) || data.len() - pos <= 12;
    let mut cursor = <AlignedCursor<Aligned64>>::from_slice(data);
    for (pos, &original) in data.iter().enumerate() {
        if !in_scope(pos) {
            continue;
        }
        for value in 0..=u8::MAX {
            if cfg!(miri) && !matches!(value, 0 | 1 | 2 | 0xFF) {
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
    let cursor = ser(&vec![true, false, true])?;
    let mut oks = 0;
    for_each_mutation(cursor.as_bytes(), |bytes| {
        if let Ok(slice) = <&[bool]>::deserialize_eps(bytes) {
            oks += 1;
            // Reading an invalid bool would be undefined behavior, so we
            // look at the bytes
            // SAFETY: a bool is a byte, and every byte is a valid u8
            let elements =
                unsafe { core::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), slice.len()) };
            assert!(elements.iter().all(|&element| element <= 1));
        }
    });
    // At least the modifications of the three elements to zero and one
    assert!(oks >= 6);

    let cursor = ser(&"aε")?;
    let mut oks = 0;
    for_each_mutation(cursor.as_bytes(), |bytes| {
        if let Ok(string) = <&str>::deserialize_eps(bytes) {
            oks += 1;
            assert!(core::str::from_utf8(string.as_bytes()).is_ok());
        }
    });
    // At least the modifications of the first byte of the string to zero
    // and one
    assert!(oks >= 2);

    let cursor = ser(&[true, false, true])?;
    let mut oks = 0;
    for_each_mutation(cursor.as_bytes(), |bytes| {
        if let Ok(array) = <&[bool; 3]>::deserialize_eps(bytes) {
            oks += 1;
            // SAFETY: an array of three bools is made of three bytes, and
            // every byte is a valid u8
            let elements = unsafe { &*(array as *const [bool; 3]).cast::<[u8; 3]>() };
            assert!(elements.iter().all(|&element| element <= 1));
        }
    });
    assert!(oks >= 6);
    Ok(())
}

// A reference to an empty sequence is accepted at the same addresses as the
// owning type
#[test]
fn test_empty_at_any_address() -> Result<()> {
    let slice = ser(&Vec::<u64>::new())?;
    let string = ser(&String::new())?;
    for offset in 0..8 {
        // The data starts at the given offset from an aligned address
        let at_offset = |data: &[u8]| {
            let mut bytes = vec![0; offset];
            bytes.extend_from_slice(data);
            <AlignedCursor<Aligned64>>::from_slice(&bytes)
        };
        let cursor = at_offset(slice.as_bytes());
        let bytes = &cursor.as_bytes()[offset..];
        assert_eq!(
            <&[u64]>::deserialize_eps(bytes).is_ok(),
            <Vec<u64>>::deserialize_eps(bytes).is_ok(),
            "offset {offset}"
        );
        let cursor = at_offset(string.as_bytes());
        let bytes = &cursor.as_bytes()[offset..];
        assert_eq!(
            <&str>::deserialize_eps(bytes).is_ok(),
            String::deserialize_eps(bytes).is_ok(),
            "offset {offset}"
        );
        assert!(<&str>::deserialize_eps(bytes).is_ok());
    }
    Ok(())
}
