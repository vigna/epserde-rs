/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::TypeInfo;

// The attributes asserting properties of a type are implemented by
// derive(Epserde); derive(TypeInfo) must reject them instead of silently
// ignoring them.
#[derive(TypeInfo)]
#[epserde(checkable)]
struct A(String);

#[derive(TypeInfo, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct B(u8, u32);

#[derive(TypeInfo)]
#[epserde(no_bit_scan)]
struct C(Vec<bool>);

#[derive(TypeInfo)]
#[epserde(no_utf8_scan)]
struct D(String);

fn main() {}
