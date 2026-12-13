use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Entry {
    flag: bool,
    value: u8,
}

// The linear-time validation of the elements of the vector is reported at
// the field, also by cargo check, even if the type has parameters
#[derive(Epserde)]
#[epserde(no_bit_scan)]
struct Holder<T> {
    v: Vec<Entry>,
    t: T,
}

fn main() {}
