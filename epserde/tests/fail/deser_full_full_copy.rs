/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(deser(full), full_copy(T))]
struct S<T> {
    data: Vec<T>,
}

fn main() {}
