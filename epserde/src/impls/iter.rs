/*
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for exact-size iterators.
//!
//! In theory all types serialized by ε-serde must be immutable. However, we
//! provide a convenience implementation that serializes [exact-size iterators]
//! returning elements that are [`Borrow<T>`] for some type `T` as boxed
//! slices of `T`.
//!
//! More precisely, we provide a [`SerIter`] type that [wraps] an iterator into
//! a type that can be serialized. We provide a [`From`] implementation for
//! convenience.
//!
//! Note, however, that you must deserialize the iterator as a vector or a
//! boxed slice; see the [example] in the crate documentation.
//!
//! [exact-size iterators]: core::iter::ExactSizeIterator
//! [`Borrow<T>`]: core::borrow::Borrow
//! [wraps]: SerIter::new
//! [example]: crate#example-structures-containing-iterators
use core::{borrow::Borrow, cell::RefCell, ops::DerefMut};

use crate::prelude::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

/// A wrapper serializing an exact-size iterator as a boxed slice.
///
/// Note that serialization consumes the wrapped iterator: serializing the
/// same [`SerIter`] a second time serializes an empty sequence, since the
/// exhausted iterator reports a length of zero.
///
/// For more information, see the [module-level documentation].
///
/// [module-level documentation]: crate::impls::iter
pub struct SerIter<T, I: ExactSizeIterator>(RefCell<I>, core::marker::PhantomData<T>);

impl<T, I: ExactSizeIterator> SerIter<T, I> {
    /// Wraps an exact-size iterator so that it can be serialized as a boxed
    /// slice of `T`.
    pub const fn new(iter: I) -> Self {
        SerIter(RefCell::new(iter), core::marker::PhantomData)
    }
}

impl<T, I> SerInner for SerIter<T, I>
where
    I: ExactSizeIterator,
    I::Item: Borrow<T>,
    T: CopyType + SerInner,
    Self: SerHelper<<T as CopyType>::Copy>,
{
    type SerType = Box<[T::SerType]>;
    const IS_ZERO_COPY: bool = false;
    helper_constants!(Self, <T as CopyType>::Copy);
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        <Self as SerHelper<<T as CopyType>::Copy>>::_ser_inner(self, backend)
    }
}

/// Writes the elements of an iterator, checking that their number is the given
/// length.
#[inline(always)]
fn write_items<I: ExactSizeIterator>(
    iter: &mut I,
    len: usize,
    mut write: impl FnMut(I::Item) -> ser::Result<()>,
) -> ser::Result<()> {
    let mut c = 0;
    for item in iter {
        // Stop before writing anything beyond the declared length, so that an
        // iterator whose len underestimates the actual number of items cannot
        // write unboundedly (the reported actual count is then a lower bound).
        c += 1;
        if c > len {
            break;
        }
        write(item)?;
    }
    if c != len {
        return Err(ser::Error::IteratorLengthMismatch {
            actual: c,
            expected: len,
        });
    }
    Ok(())
}

impl<T, I> SerHelper<Zero> for SerIter<T, I>
where
    I: ExactSizeIterator,
    I::Item: Borrow<T>,
    T: ZeroCopy,
{
    zero_seq_constants!(T);

    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        check_zero_copy::<T>();
        let mut iter = self.0.borrow_mut();
        let len = iter.len();
        backend.write("len", &len)?;
        backend.align::<T>()?;
        write_items(iter.deref_mut(), len, |item| {
            backend.write_values(core::slice::from_ref(item.borrow()))
        })
    }
}

impl<T, I> SerHelper<Deep> for SerIter<T, I>
where
    I: ExactSizeIterator,
    I::Item: Borrow<T>,
    T: DeepCopy,
{
    crate::chain_constants!(T);

    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        let mut iter = self.0.borrow_mut();
        let len = iter.len();
        backend.write("len", &len)?;
        // We go through write so that schema-recording backends see the same
        // per-item structure as the serialization of a vector.
        write_items(iter.deref_mut(), len, |item| {
            backend.write("item", item.borrow())
        })
    }
}

impl<T, I: ExactSizeIterator + core::fmt::Debug> core::fmt::Debug for SerIter<T, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Print the wrapped iterator, not the internal RefCell.
        match self.0.try_borrow() {
            Ok(iter) => f.debug_tuple("SerIter").field(&&*iter).finish(),
            Err(_) => f
                .debug_tuple("SerIter")
                .field(&format_args!("<borrowed>"))
                .finish(),
        }
    }
}

impl<T, I: ExactSizeIterator> From<I> for SerIter<T, I> {
    fn from(iter: I) -> Self {
        SerIter::new(iter)
    }
}
