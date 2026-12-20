/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, bound(ser = "T: Clone"))]
struct Ser<T: ZeroCopy> {
    data: T,
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, bound(deser = "T: Clone"))]
struct Deser<T: ZeroCopy> {
    data: T,
}

fn main() {}
