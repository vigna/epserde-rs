/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Checked methods available without the feature std.

#![cfg(feature = "derive")]

use anyhow::Result;
use epserde::deser::Error;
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

    let mem_case = <Data<Vec<Flagged>>>::read_mem(bytes, bytes.len())?;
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
