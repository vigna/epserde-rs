/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A deserialized reference to a value cannot outlive the serialized data
fn main() {
    let value: &(u64, u64);
    {
        let mut cursor = <AlignedCursor<Aligned64>>::new();
        (1_u64, 2_u64).serialize(&mut cursor).unwrap();
        value = <&(u64, u64)>::deserialize_eps(cursor.as_bytes()).unwrap();
    }
    println!("{value:?}");
}
