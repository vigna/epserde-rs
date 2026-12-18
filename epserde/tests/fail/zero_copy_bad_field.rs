/*
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
struct NotZeroCopy(usize);

impl PadTo for NotZeroCopy {
    const PAD_TO: usize = 0;
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Bad(NotZeroCopy);

fn main() {}
