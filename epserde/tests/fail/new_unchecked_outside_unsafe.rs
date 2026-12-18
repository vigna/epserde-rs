/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// A backend in unchecked mode can be created only by taking responsibility
// for the data

fn main() {
    let _ = epserde::deser::SliceWithPos::new_unchecked(&[]);
    let mut reader: &[u8] = &[];
    let _ = epserde::deser::ReaderWithPos::new_unchecked(&mut reader);
}
