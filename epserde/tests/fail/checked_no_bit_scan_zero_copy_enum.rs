use epserde::prelude::*;

// The tags of a zero-copy enum have invalid bit patterns
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_bit_scan)]
enum Kind {
    A,
    B,
}

fn main() {}
