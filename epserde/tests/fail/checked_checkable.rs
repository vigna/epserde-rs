use core::hash::Hash;
use epserde::prelude::*;
use epserde::ser::WriteWithNames;

// A type with hand-written (de)serialization code not implementing Checkable
#[derive(Debug, PartialEq)]
pub struct N(u64);
unsafe impl CopyType for N { type Copy = Deep; }
impl TypeHash for N { fn type_hash(h: &mut impl core::hash::Hasher) { "N".hash(h); } }
impl AlignHash for N { fn align_hash(_h: &mut impl core::hash::Hasher, _o: &mut usize) {} }
impl SerInner for N {
    type SerType = N;
    const IS_ZERO_COPY: bool = false;
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        unsafe { WriteWithNames::write(backend, "0", &self.0) }
    }
}
impl HasDeserType for N {
    type DeserType<'b> = N;
    fn __check_covariance<'l: 's, 's>(p: epserde::deser::CovariantProof<N>) -> epserde::deser::CovariantProof<N> { p }
}

impl DeserFullInner for N {
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(N(unsafe { u64::_deser_full_inner(backend)? }))
    }
}

impl DeserEpsInner for N {
    const EPS_ALIGN_OF: usize = u64::EPS_ALIGN_OF;

    unsafe fn _deser_eps_inner<'c>(backend: &mut epserde::deser::SliceWithPos<'c>) -> deser::Result<N> {
        Ok(N(unsafe { u64::_deser_full_inner(backend)? }))
    }
}
// The attribute reports at the field that its type is not Checkable, also
// for a type with parameters
#[derive(Epserde)]
#[epserde(checkable)]
pub struct Holder<T> {
    n: N,
    t: T,
}

fn main() {}
