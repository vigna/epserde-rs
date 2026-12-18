/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A deserialized reference cannot outlive the serialized data
fn main() {
    let slice: &[u64];
    {
        let mut cursor = <AlignedCursor<Aligned64>>::new();
        vec![1_u64].serialize(&mut cursor).unwrap();
        slice = <&[u64]>::deserialize_eps(cursor.as_bytes()).unwrap();
    }
    println!("{slice:?}");
}
