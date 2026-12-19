/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::deser::MemCase;
use epserde::prelude::*;
use mem_dbg::{False, FlatType, HashMap, MemSize, SizeFlags};
use std::sync::Mutex;

static LEAK: Mutex<Option<&'static [u64]>> = Mutex::new(None);

#[derive(Epserde)]
struct Leak<T>(T);

impl FlatType for Leak<&'static [u64]> {
    type Flat = False;
}

impl MemSize for Leak<&'static [u64]> {
    fn mem_size_rec(&self, _: SizeFlags, _: &mut HashMap<usize, usize>) -> usize {
        *LEAK.lock().unwrap() = Some(self.0);
        size_of::<Self>()
    }
}

// The implementation must be available for all lifetimes: otherwise, this
// function would store a reference that can outlive the backend
fn leak(case: MemCase<Leak<Vec<u64>>>) {
    case.mem_size(SizeFlags::default());
}

fn main() {}
