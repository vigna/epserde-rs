/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Example showing how the standard behavior of ε-serde on primitive types
//! (returning a value rather than a reference) is somewhat custom: if we derive
//! code for a zero-copy newtype containing just a `usize`, the associated
//! deserialization type is a reference.
//!
//! Please compile with the "schema" feature to see the schema output.

use epserde::{deser::DeserType, prelude::*, ser::SerType};

#[derive(Epserde, Copy, Debug, PartialEq, Eq, Default, Clone)]
#[repr(C)]
#[epserde(zero_copy)]
struct USize(usize);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Serializing type: {}", core::any::type_name::<USize>());
    println!(
        "Associated serialization type: {}",
        core::any::type_name::<SerType<USize>>()
    );
    println!();

    let data = USize(0);
    let mut cursor = <AlignedCursor<Aligned16>>::new();

    // Serialize
    #[cfg(feature = "schema")]
    {
        let schema = data.serialize_with_schema_checked(&mut cursor)?;
        println!("{}", schema.to_csv_with_data(cursor.as_bytes()));
        println!();
    }
    #[cfg(not(feature = "schema"))]
    let _bytes_written = data.serialize_checked(&mut cursor)?;

    // Do a full-copy deserialization
    cursor.set_position(0);
    let full = <USize>::deserialize_full_checked(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<USize>(),
    );
    println!("Value: {:x?}", full);
    assert_eq!(data, full);

    println!();

    // Do an ε-copy deserialization (which will be zero-copy deserialization)
    let eps = <USize>::deserialize_eps_checked(cursor.as_bytes())?;
    println!(
        "ε-copy deserialization: returns the associated deserialization type {}",
        core::any::type_name::<DeserType<'_, USize>>(),
    );
    println!("Value: {:x?}", eps);
    assert_eq!(data, *eps);

    #[cfg(not(feature = "schema"))]
    println!("\nPlease compile with the \"schema\" feature to see the schema output");
    Ok(())
}
