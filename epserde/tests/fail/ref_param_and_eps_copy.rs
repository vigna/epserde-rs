/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// T is left verbatim inside the reference, but the field value replaces it
#[derive(Epserde)]
struct SliceAndValue<'a, T: ZeroCopy> {
    data: &'a [T],
    value: T,
}

fn main() {}
