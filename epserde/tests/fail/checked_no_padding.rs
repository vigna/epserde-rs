use epserde::prelude::*;

// The layout of a zero-copy type without parameters is checked at the
// definition
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct Padded {
    a: u8,
    b: u32,
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct AlsoPadded {
    a: u8,
    b: u32,
}

// The types of the fields are checked at the definition, too
#[derive(Epserde)]
#[epserde(no_padding)]
struct Holder<T> {
    v: Vec<AlsoPadded>,
    t: T,
}

fn main() {}
