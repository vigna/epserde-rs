/*
 * SPDX-FileCopyrightText: 2025 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for references and smart pointers.
//!
//! This module provides implementations of serialization traits for (mutable)
//! references. Moreover, it provides (de)serialization support for [`Box`],
//! [`Rc`] and [`Arc`] (with the `std` feature, or through the `alloc` crate in
//! `no_std` builds; [`Arc`] requires a target with atomic pointers).
//!
//! While references have the obvious semantics (we serialize the referred
//! value), smart pointers are supported by erasure: if a type parameter has
//! value `Box<T>`, `Rc<T>`, or `Arc<T>`, we serialize `T` in its place (with
//! the exception of boxed slices and `Box<str>`, which have their own
//! treatment in [`boxed_slice`] and [`string`]).
//!
//! Upon deserialization, if the type parameter is `T` we deserialize `T`, but
//! if it is `Box<T>`, `Rc<T>`, or `Arc<T>` we deserialize `T` and then wrap
//! it in the appropriate smart pointer.
//!
//! In particular, this means that it is always possible to wrap in a smart
//! pointer type parameters, even if the serialized data did not come from a
//! smart pointer.
//!
//! Sharing is not preserved: a value reachable through several smart pointers
//! (e.g., two clones of an [`Rc`]) is serialized once for each of them, and
//! deserialized as separate values.
//!
//! A reference to a zero-copy value supports ε-copy deserialization, and its
//! deserialization type is a reference to the serialized data, provided that
//! the same is true of the value: this excludes primitive types, nonzero
//! integers, and the zero-sized types of the standard library (e.g., `()` and
//! [`PhantomData`]), which are ε-copy deserialized by value. As a reference
//! cannot own the value, references do not support full-copy deserialization.
//!
//! `Box<T>`, `Rc<T>`, and `Arc<T>` implement only the (de)serialization traits,
//! and not [`CopyType`] or [`TypeHash`], so they cannot appear as sequence
//! elements (e.g., `Vec<Box<T>>`) or as [`PhantomData`] parameters. Boxed
//! slices and `Box<str>` are again the exception, having their own complete
//! implementations.
//!
//! We also provide an implementation of [`TypeHash`] for `*const T`, which is
//! useful to write tuples in [`PhantomData`] with unsized type parameters, such
//! as `PhantomData<(*const T, U)>` when `T` is unsized.
//! Analogously, the implementations of [`TypeHash`] for `&T` and `&mut T`, for
//! sized `T`, make it possible to use `PhantomData<&'a T>` as a marker for a
//! lifetime parameter.
//!
//! # Examples
//!
//! In this example we serialize a vector wrapped in an [`Rc`], but then we
//! deserialize it as a plain vector, or even wrapped with an [`Arc`]:
//!
//! ```
//! # use epserde::prelude::*;
//! # use std::rc::Rc;
//! # use std::sync::Arc;
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let v = vec![1, 2, 3, 4, 5];
//! let mut cursor = <AlignedCursor<Aligned16>>::new();
//! Rc::new(v).serialize(&mut cursor)?;
//! // Rc is erased
//! cursor.set_position(0);
//! let _no_rc = <Vec<i32>>::deserialize_full(&mut cursor)?;
//!
//! // In fact, we can deserialize wrapping in any smart pointer
//! cursor.set_position(0);
//! let _no_rc_but_arc = <Arc<Vec<i32>>>::deserialize_full(&mut cursor)?;
//! # Ok(())
//! # }
//! ```
//!
//! The same is true of fields, provided that their type is a type parameter:
//! ```
//! # use epserde::prelude::*;
//! # use std::rc::Rc;
//! # use std::sync::Arc;
//! # #[cfg(feature = "derive")]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! #[derive(Epserde)]
//! struct Data<A>(A);
//! let data = Data(Rc::new(vec![1, 2, 3, 4, 5]));
//! let mut cursor = <AlignedCursor<Aligned16>>::new();
//! data.serialize(&mut cursor)?;
//! // Rc is erased
//! cursor.set_position(0);
//! let _no_rc = <Data<Vec<i32>>>::deserialize_full(&mut cursor)?;
//!
//! // In fact, we can deserialize wrapping in any smart pointer
//! cursor.set_position(0);
//! let _no_rc_but_arc = <Data<Arc<Vec<i32>>>>::deserialize_full(&mut cursor)?;
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "derive"))]
//! # fn main() {}
//! ```
//!
//! [`boxed_slice`]: crate::impls::boxed_slice
//! [`string`]: crate::impls::string
//! [`PhantomData`]: core::marker::PhantomData

use crate::{check_covariance, prelude::*, traits::*};
use ser::*;

macro_rules! impl_ser {
    ($type:ty) => {
        impl<T: SerInner> SerInner for $type {
            type SerType = T::SerType;
            // Smart pointers and references are never zero-copy, regardless
            // of T: they carry a pointer and do not implement CopyType.
            crate::chain_constants!(T);

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                <T as SerInner>::_ser_inner(self, backend)
            }
        }
    };
}

// For use with PhantomData<(*const T, ...)>, with T unsized

impl<T: ?Sized + TypeHash> TypeHash for *const T {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "*const");
        T::type_hash(hasher);
    }
}

// For use with PhantomData<&'a T>, the idiomatic marker for a lifetime
// parameter. References to slices and to strings have their own
// implementations, which do not overlap with these, as T is sized

impl<T: TypeHash> TypeHash for &T {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "&");
        T::type_hash(hasher);
    }
}

impl<T: TypeHash> TypeHash for &mut T {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "&mut");
        T::type_hash(hasher);
    }
}

impl_ser!(&T);
impl_ser!(&mut T);

// The bound on the deserialization type selects the zero-copy types that are
// ε-copy deserialized as references to the serialized data. It excludes the
// types deserialized by value, such as primitive types, whose serialized data
// might not be aligned. Deep-copy values are not part of the serialized data.

impl<T: for<'b> ZeroCopy<Type<'b> = &'b T>> Deser for &T {
    type Type<'a> = &'a T;
    check_covariance!();
}

impl<T: for<'b> ZeroCopy<Type<'b> = &'b T>> DeserEpsInner for &T {
    const EPS_ALIGN_OF: usize = T::EPS_ALIGN_OF;

    #[inline(always)]
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::Type<'a>> {
        T::_deser_eps_inner(backend)
    }
}

#[cfg(not(feature = "std"))]
mod imports {
    pub use alloc::boxed::Box;
    pub use alloc::rc::Rc;
    #[cfg(target_has_atomic = "ptr")]
    pub use alloc::sync::Arc;
}
#[cfg(feature = "std")]
mod imports {
    pub use std::rc::Rc;
    pub use std::sync::Arc;
}
use imports::*;

macro_rules! impl_all {
    ($type:ident) => {
        impl_ser!($type<T>);

        impl<T: Deser> Deser for $type<T> {
            type Type<'a> = $type<DeserType<'a, T>>;
            // SAFETY: Box/Rc/Arc are covariant in T, and T::Type is
            // covariant (enforced by T's own __check_covariance).
            crate::unsafe_assume_covariance!(T);
        }

        impl<T: DeserFullInner> DeserFullInner for $type<T> {
            #[inline(always)]
            fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
                <T as DeserFullInner>::_deser_full_inner(backend).map($type::new)
            }
        }

        impl<T: DeserEpsInner> DeserEpsInner for $type<T> {
            const EPS_ALIGN_OF: usize = T::EPS_ALIGN_OF;

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::Type<'a>> {
                <T as DeserEpsInner>::_deser_eps_inner(backend).map($type::new)
            }
        }
    };
}

impl_all!(Box);
// Arc does not exist on targets without atomic pointers (e.g., thumbv6m)
#[cfg(target_has_atomic = "ptr")]
impl_all!(Arc);
impl_all!(Rc);
