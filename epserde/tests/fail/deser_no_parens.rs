/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(deser)]
struct S<T> {
    data: T,
}

#[derive(Epserde)]
#[epserde(deser())]
struct Empty<T> {
    data: T,
}

fn main() {}
