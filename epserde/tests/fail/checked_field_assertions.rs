use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(no_bit_scan)]
pub struct Holder<T> {
    #[epserde(force_full_copy)]
    v: Vec<T>,
}

// An instantiation violating the attributes of the generic type is reported
// at the field of a type with an attribute
#[derive(Epserde)]
#[epserde(no_utf8_scan)]
pub struct Outer {
    good: Holder<u8>,
    bad: Holder<bool>,
}

// And by the macros, all of which evaluate the assertions of the types
epserde::assert_no_utf8_scan!(Holder<u8>, Vec<Holder<char>>);
epserde::assert_no_padding!(Option<Holder<i32>>, Holder<bool>);

fn main() {}
