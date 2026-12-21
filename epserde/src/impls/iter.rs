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
//! boxed slice; see the [example] in the crate documentation. Moreover,
//! serialization consumes the iterator, so a [`SerIter`] can be serialized only
//! once.
//!
//! [exact-size iterators]: core::iter::ExactSizeIterator
//! [`Borrow<T>`]: core::borrow::Borrow
//! [wraps]: SerIter::new
//! [example]: crate#structures-containing-iterators
use core::{borrow::Borrow, cell::RefCell};

use crate::prelude::*;
use crate::traits::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

/// A wrapper serializing an exact-size iterator as a boxed slice.
///
/// Serialization consumes the wrapped iterator, so a [`SerIter`] can be
/// serialized only once: a second serialization returns the error
/// [`IteratorConsumed`].
///
/// For more information, see the [module-level documentation].
///
/// [module-level documentation]: crate::impls::iter
/// [`IteratorConsumed`]: crate::ser::Error::IteratorConsumed
pub struct SerIter<T, I: ExactSizeIterator>(RefCell<Option<I>>, core::marker::PhantomData<T>);

impl<T, I: ExactSizeIterator> SerIter<T, I> {
    /// Wraps an exact-size iterator so that it can be serialized as a boxed
    /// slice of `T`.
    pub const fn new(iter: I) -> Self {
        SerIter(RefCell::new(Some(iter)), core::marker::PhantomData)
    }

    /// Takes the wrapped iterator, which can be done only once.
    fn take(&self) -> ser::Result<I> {
        match self.0.borrow_mut().take() {
            Some(iter) => Ok(iter),
            None => Err(ser::Error::IteratorConsumed),
        }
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
        let mut iter = self.take()?;
        let len = iter.len();
        backend.write("len", &len)?;
        backend.align::<T>()?;
        write_items(&mut iter, len, |item| {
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
        let mut iter = self.take()?;
        let len = iter.len();
        backend.write("len", &len)?;
        // We go through write so that schema-recording backends see the same
        // per-item structure as the serialization of a vector.
        write_items(&mut iter, len, |item| backend.write("item", item.borrow()))
    }
}

impl<T, I: ExactSizeIterator + core::fmt::Debug> core::fmt::Debug for SerIter<T, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Print the wrapped iterator, not the internal RefCell.
        match self.0.try_borrow() {
            Ok(iter) => match &*iter {
                Some(iter) => f.debug_tuple("SerIter").field(iter).finish(),
                None => f
                    .debug_tuple("SerIter")
                    .field(&format_args!("<consumed>"))
                    .finish(),
            },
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
