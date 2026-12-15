use epserde::prelude::*;

// Field types mentioning Self are checked at the definition, too

trait Payload {
    type Value;
}

#[derive(Epserde)]
#[epserde(no_bit_scan)]
struct Bits {
    good: [Vec<u8>; Self::LEN],
    bad: [Vec<bool>; Self::LEN],
}

impl Bits {
    const LEN: usize = 2;
}

#[derive(Epserde)]
#[epserde(no_utf8_scan)]
struct Utf8 {
    bad: <Self as Payload>::Value,
}

impl Payload for Utf8 {
    type Value = String;
}

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct Padded {
    a: [u8; Self::LEN],
    b: u32,
}

impl Padded {
    const LEN: usize = 3;
}

fn main() {}
