/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(deser(full))]
struct S<T> {
    #[epserde(force_full_copy)]
    data: Vec<T>,
}

fn main() {}
