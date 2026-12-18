use epserde::TypeInfo;
use epserde::prelude::*;

// The attribute checkable does not exist, as every type can be used with the
// safe methods: the derive macros say so
#[derive(Epserde)]
#[epserde(checkable)]
pub struct Holder<T> {
    n: u64,
    t: T,
}

#[derive(Epserde)]
#[epserde(no_bit_scan, checkable)]
pub struct Other(Vec<u8>);

#[derive(TypeInfo)]
#[epserde(checkable)]
pub struct Info(String);

fn main() {}
