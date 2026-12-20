/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Example showing how the standard behavior of ε-serde on primitive types
//! (returning a value rather than a reference) is somewhat custom: the
//! deserialization type associated to a one-element tuple containing just a
//! `usize` is a reference.
//!
//! The example prints the schema of the serialized data, so it requires the
//! feature "schema".

use epserde::{deser::DeserType, prelude::*, ser::SerType};

type Type = (usize,);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Serializing type: {}", core::any::type_name::<Type>());
    println!(
        "Associated serialization type: {}",
        core::any::type_name::<SerType<Type>>()
    );
    println!();

    let data = (0_usize,);
    let mut cursor = <AlignedCursor<Aligned16>>::new();

    // Serialize
    let schema = data.serialize_with_schema(&mut cursor)?;
    println!("{}", schema.to_csv_with_data(cursor.as_bytes()));
    println!();

    // Do a full-copy deserialization
    cursor.set_position(0);
    let full = <Type>::deserialize_full(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<Type>(),
    );
    println!("Value: {:x?}", full);
    assert_eq!(data, full);

    println!();

    // Do an ε-copy deserialization (which will be zero-copy deserialization)
    let eps = <Type>::deserialize_eps(cursor.as_bytes())?;
    println!(
        "ε-copy deserialization: returns the associated deserialization type {}",
        core::any::type_name::<DeserType<'_, Type>>(),
    );
    println!("Value: {:x?}", eps);
    assert_eq!(data, *eps);

    Ok(())
}
