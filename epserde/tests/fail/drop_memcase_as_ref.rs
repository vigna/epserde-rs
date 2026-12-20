/*
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

fn main() {
    let v = vec![0, 10, 20, 30, 40];

    let mut buffer = Vec::new();
    v.serialize(&mut buffer).unwrap();
    let mut cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { Vec::<i32>::read_mem_unchecked(&mut cursor, buffer.len()).unwrap() };
    let r = mem_case.uncase().as_ref();
    let r = r.clone();
    drop(mem_case);
    let _r = r;
}
