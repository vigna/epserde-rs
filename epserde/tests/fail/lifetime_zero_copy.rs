/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::marker::PhantomData;
use epserde::TypeInfo;
use epserde::prelude::*;

// Zero-copy types have no lifetime parameters
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Z<'a>(u8, PhantomData<&'a ()>);

#[derive(TypeInfo, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Y<'a>(u8, PhantomData<&'a ()>);

fn main() {}
