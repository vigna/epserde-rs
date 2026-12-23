// An attribute macro following the derive macro adds a field to a tuple
// structure.

use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[epserde_test_attr::replace("(u8", "(u8, bool")]
#[repr(C)]
#[epserde(zero_copy)]
struct Data(u8);

fn main() {}
