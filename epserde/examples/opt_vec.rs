/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Example showcasing serialization of an `Option`.
//!
//! Please compile with the "schema" feature to see the schema output.

use epserde::{deser::DeserType, prelude::*, ser::SerType};

type Type = Option<Vec<i32>>;
type TypeBoxed = Option<Box<[i32]>>;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Serializing type: {}", core::any::type_name::<Type>());
    println!(
        "Associated serialization type: {}",
        core::any::type_name::<SerType<Type>>()
    );
    println!();

    let data = Some(vec![0, 1, 2, 3]);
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

    // Do a full-copy deserialization with a vector
    cursor.set_position(0);
    let full = <Type>::deserialize_full_checked(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<Type>(),
    );
    println!("Value: {:x?}", full);

    println!();

    // Do a full-copy deserialization with a boxed slice
    cursor.set_position(0);
    let full = <TypeBoxed>::deserialize_full_checked(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<TypeBoxed>(),
    );
    println!("Value: {:x?}", full);

    println!();
    // Do an ε-copy deserialization
    let eps = <Type>::deserialize_eps_checked(cursor.as_bytes())?;
    println!(
        "ε-copy deserialization: returns the associated deserialization type {}",
        core::any::type_name::<DeserType<'_, Type>>(),
    );
    println!("Value: {:x?}", eps);

    let mut cursor = <AlignedCursor<Aligned16>>::new();
    println!("\n");

    let data: Type = None;

    // Serialize
    #[cfg(feature = "schema")]
    {
        let schema = data.serialize_with_schema_checked(&mut cursor)?;
        println!("{}", schema.to_csv_with_data(cursor.as_bytes()));
        println!();
    }
    #[cfg(not(feature = "schema"))]
    let _bytes_written = data.serialize_checked(&mut cursor)?;

    // Do a full-copy deserialization with a vector
    cursor.set_position(0);
    let full = <Type>::deserialize_full_checked(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<Type>(),
    );
    println!("Value: {:x?}", full);

    println!();

    // Do a full-copy deserialization with a boxed slice
    cursor.set_position(0);
    let full = <TypeBoxed>::deserialize_full_checked(&mut cursor)?;
    println!(
        "Full-copy deserialization: returns the deserializing type {}",
        core::any::type_name::<TypeBoxed>(),
    );
    println!("Value: {:x?}", full);

    println!();

    // Do an ε-copy deserialization
    let eps = <Type>::deserialize_eps_checked(cursor.as_bytes())?;
    println!(
        "ε-copy deserialization: returns the associated deserialization type {}",
        core::any::type_name::<DeserType<'_, Type>>(),
    );
    println!("Value: {:x?}", eps);

    #[cfg(not(feature = "schema"))]
    println!("\nPlease compile with the \"schema\" feature to see the schema output");
    Ok(())
}
