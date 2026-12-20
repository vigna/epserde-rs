/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Checked methods available without the feature std.

#![cfg(feature = "derive")]

use anyhow::Result;
use epserde::deser::{self, Error, ReadNoStd};
use epserde::prelude::*;

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct Flagged {
    value: u8,
    flag: bool,
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Data<T> {
    values: Vec<u64>,
    name: String,
    flagged: T,
}

#[test]
fn test_round_trip() -> Result<()> {
    let data = Data {
        // Longer than the memory allocated at once without a hint on the
        // length of the input
        values: (0..20_000).collect(),
        name: "name".to_string(),
        flagged: vec![
            Flagged {
                value: 1,
                flag: true,
            };
            3
        ],
    };

    let mut cursor = <AlignedCursor>::new();
    data.serialize(&mut cursor)?;
    let bytes = cursor.as_bytes();

    let full = <Data<Vec<Flagged>>>::deserialize_full(&mut &bytes[..])?;
    assert_eq!(full, data);

    let eps = <Data<Vec<Flagged>>>::deserialize_eps(bytes)?;
    assert_eq!(eps.values, data.values);
    assert_eq!(eps.name, data.name);
    assert_eq!(eps.flagged, data.flagged);

    let mem_case = <Data<Vec<Flagged>>>::read_mem(&mut &bytes[..], bytes.len())?;
    assert_eq!(mem_case.uncase().flagged, data.flagged);

    // The last byte is the flag of the last element
    let len = bytes.len();
    cursor.as_bytes_mut()[len - 1] = 2;
    let bytes = cursor.as_bytes();
    assert!(matches!(
        typed(<Data<Vec<Flagged>>>::deserialize_full(&mut &bytes[..])),
        Err(Error::InvalidValue(_))
    ));
    assert!(matches!(
        typed(<Data<Vec<Flagged>>>::deserialize_eps(bytes)),
        Err(Error::InvalidValue(_))
    ));
    Ok(())
}

/// A reader that does not implement `std::io::Read`.
struct Source<'a> {
    data: &'a [u8],
}

impl ReadNoStd for Source<'_> {
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()> {
        ReadNoStd::read_exact(&mut self.data, buf)
    }
}

// The reader is available after reading, with and without std
#[test]
fn test_read_mem_consecutive() -> Result<()> {
    let mut first = <AlignedCursor<Aligned16>>::new();
    let first_len = vec![1_u32, 2, 3].serialize(&mut first)?;
    let mut second = <AlignedCursor<Aligned16>>::new();
    let second_len = String::from("abc").serialize(&mut second)?;
    let data = [first.as_bytes(), second.as_bytes()].concat();

    let mut source = Source { data: &data };
    let case = <Vec<u32>>::read_mem(&mut source, first_len)?;
    assert_eq!(*case.uncase(), [1, 2, 3]);
    let case = String::read_mem(&mut source, second_len)?;
    assert_eq!(*case.uncase(), "abc");
    assert!(source.data.is_empty());

    // Byte slices are readers with and without std
    let mut slice = data.as_slice();
    let case = <Vec<u32>>::read_mem(&mut slice, first_len)?;
    assert_eq!(*case.uncase(), [1, 2, 3]);
    assert_eq!(slice, second.as_bytes());
    Ok(())
}
