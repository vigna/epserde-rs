use epserde::prelude::*;

// Zero-copy types contain no strings
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_utf8_scan)]
struct Point {
    x: u32,
    y: u32,
}

fn main() {}
