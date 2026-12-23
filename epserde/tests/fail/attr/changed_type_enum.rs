// An attribute macro following the derive macro changes the type of a field of a
// variant into a type of the same size with invalid bit patterns.

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[epserde_test_attr::replace("B(u8", "B(bool")]
#[repr(C)]
#[epserde(zero_copy)]
enum Data {
    A,
    B(u8),
}

fn main() {}
