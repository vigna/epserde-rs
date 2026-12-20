/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// One error for each field, plus those caused by the ZeroCopy bound
#[derive(Epserde)]
struct SeqParams<A: Clone, B: ZeroCopy> {
    a: Vec<A>,
    b: Box<[A]>,
    c: [B; 4],
}

fn main() {}
