// An attribute macro following the derive macro adds a field that is not
// zero-copy.

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[epserde_test_attr::replace("a: u8", "a: u8, b: &'static str")]
#[repr(C)]
#[epserde(zero_copy)]
struct Data {
    a: u8,
}

fn main() {}
