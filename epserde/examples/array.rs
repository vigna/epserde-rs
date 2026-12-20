/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Example of zero-copy deserialization of an array.
//!
//! The example prints the schema of the serialized data, so it requires the
//! feature "schema".

use epserde::{prelude::*, ser::SerType};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Serializing type: {}", core::any::type_name::<[i32; 10]>());
    println!(
        "Associated serialization type: {}",
        core::any::type_name::<SerType<[i32; 10]>>()
    );
    println!();

    let data = [1; 10];
    let mut cursor = <AlignedCursor<Aligned16>>::new();

    // Serialize
    let schema = data.serialize_with_schema(&mut cursor)?;
    println!("{}", schema.to_csv_with_data(cursor.as_bytes()));
    println!();

    // Do a full-copy deserialization
    cursor.set_position(0);
    let full = <[i32; 10]>::deserialize_full(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<[i32; 10]>(),
    );
    println!("Value: {:x?}", full);

    println!();

    // Do an ε-copy deserialization (which will be a zero-copy deserialization)
    let eps = <[i32; 10]>::deserialize_eps(cursor.as_bytes())?;
    println!(
        "ε-copy deserialization: returns the associated deserialization type {}",
        core::any::type_name::<DeserType<'_, [i32; 10]>>(),
    );
    println!("Value: {:x?}", eps);

    Ok(())
}
