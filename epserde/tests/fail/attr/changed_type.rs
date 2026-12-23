// An attribute macro following the derive macro changes the type of a field into
// a type of the same size with invalid bit patterns.

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[epserde_test_attr::replace("a: u8", "a: bool")]
#[repr(C)]
#[epserde(zero_copy)]
struct Data {
    a: u8,
}

fn main() {}
