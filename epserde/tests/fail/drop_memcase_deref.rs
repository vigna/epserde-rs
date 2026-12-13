/*
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;
use core::ops::Deref;

#[allow(suspicious_double_ref_op)]
fn main() {
    let v = vec![0, 10, 20, 30, 40];

    let mut buffer = Vec::new();
    unsafe { v.serialize_unchecked(&mut buffer).unwrap() };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { Vec::<i32>::read_mem_unchecked(cursor, buffer.len()).unwrap() };
    let d = mem_case.deref();
    let d = d.clone();
    drop(mem_case);
    let _d = d;
}
