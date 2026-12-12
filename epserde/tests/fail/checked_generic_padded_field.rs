use epserde::prelude::*;

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padding {
    a: u8,
    b: u32,
}

// The padding of the field type is reported at the definition, also by
// cargo check, even if the type has parameters
#[derive(Epserde)]
#[epserde(checkable)]
struct Holder<T> {
    v: Vec<Padding>,
    t: T,
}

fn main() {}
