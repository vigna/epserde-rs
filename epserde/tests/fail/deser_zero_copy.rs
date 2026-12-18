/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A zero-copy type supports both kinds of deserialization
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, deser(full))]
struct Z(u8);

fn main() {}
