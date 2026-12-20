/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::marker::PhantomData;
use epserde::prelude::*;

#[derive(Epserde)]
struct NoParameter<A> {
    data: A,
    #[epserde(force_full_copy)]
    len: usize,
}

#[derive(Epserde)]
struct InPhantomData<A> {
    data: A,
    #[epserde(force_full_copy)]
    marker: PhantomData<A>,
}

#[derive(Epserde)]
#[epserde(full_copy(A))]
struct FullCopyParameter<A> {
    #[epserde(force_full_copy)]
    data: A,
}

#[derive(Epserde)]
enum Enum<A> {
    Data(A),
    Len(#[epserde(force_full_copy)] usize),
}

fn main() {}
