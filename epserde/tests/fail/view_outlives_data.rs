/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde, Debug)]
struct View<'a> {
    data: &'a [u8],
    name: &'a str,
    len: usize,
}

// A deserialized view cannot outlive the serialized data
fn main() {
    let view: View;
    {
        let mut cursor = <AlignedCursor<Aligned64>>::new();
        View {
            data: &[1],
            name: "view",
            len: 1,
        }
        .serialize(&mut cursor)
        .unwrap();
        view = View::deserialize_eps(cursor.as_bytes()).unwrap();
    }
    println!("{view:?}");
}
