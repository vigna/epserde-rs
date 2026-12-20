/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits and implementations to write named fields during serialization.
//!
//! [`SerInner::_ser_inner`] writes on a [`WriteWithNames`], rather
//! than on a [`WriteWithPos`], with the purpose of easily recording write
//! events happening during a serialization.

use super::*;

/// Trait extending [`WriteWithPos`] with methods providing alignment,
/// serialization of named data, and writing of byte slices of zero-copy types.
///
/// The purpose of this trait is that of interposing between [`SerInner`] and
/// the underlying [`WriteWithPos`] a layer in which serialization operations
/// can be easily intercepted and recorded. In particular, serialization methods
/// must use the methods of this trait if they want to record the schema of the
/// serialized data; this is true (maybe counterintuitively) even of ancillary
/// data such as tags and slice lengths: see [`helpers`] or the [implementation
/// of `Option`] for examples. All methods have a default implementation; other
/// implementations must write exactly the same bytes as the default
/// implementations.
///
/// There are two implementations of [`WriteWithNames`]: [`WriterWithPos`],
/// which uses the default implementation, and, with the feature `schema`,
/// [`SchemaWriter`], which additionally records a [`Schema`] of the serialized
/// data.
///
/// [implementation of `Option`]: impls::prim
/// [`Schema`]: https://docs.rs/epserde/latest/epserde/ser/struct.Schema.html
/// [`SchemaWriter`]: https://docs.rs/epserde/latest/epserde/ser/struct.SchemaWriter.html
pub trait WriteWithNames: WriteWithPos + Sized {
    /// Adds zero padding so that `self.pos()` becomes a multiple of
    /// `V::PAD_TO`.
    ///
    /// Other implementations must write the same number of zeros.
    fn align<V: PadTo>(&mut self) -> Result<()> {
        let padding = pad_align_to(self.pos(), V::PAD_TO);
        // Usually there is little padding, and then no function is invoked
        if padding == 0 {
            Ok(())
        } else if padding <= ZEROS.len() {
            self.write_all(&ZEROS[..padding])
        } else {
            write_zeros(self, padding)
        }
    }

    /// Writes a value with an associated name.
    ///
    /// The default implementation simply delegates to [`SerInner::_ser_inner`].
    /// Other implementations might use the name information (e.g.,
    /// [`SchemaWriter`]), but they must in the end delegate to
    /// [`SerInner::_ser_inner`].
    ///
    /// [`SchemaWriter`]: https://docs.rs/epserde/latest/epserde/ser/struct.SchemaWriter.html
    fn write<V: SerInner>(&mut self, _field_name: &str, value: &V) -> Result<()> {
        value._ser_inner(self)
    }

    /// Writes the memory representation of a slice of values of a zero-copy
    /// type, replacing padding bytes with zeros.
    ///
    /// The default implementation calls [`WriteNoStd::write_all`] once, if the
    /// type has no padding (see [`ZeroCopy::NO_PADDING_BYTES`]); otherwise, it
    /// copies the values to a buffer, and calls [`WriteNoStd::write_all`] on
    /// consecutive pieces of their memory representation, which might end inside
    /// a value. Other implementations might use the type information in `V`
    /// (e.g., [`SchemaWriter`]).
    ///
    /// [`ZeroCopy::NO_PADDING_BYTES`]: crate::traits::ZeroCopy::NO_PADDING_BYTES
    /// [`SchemaWriter`]: https://docs.rs/epserde/latest/epserde/ser/struct.SchemaWriter.html
    fn write_values<V: ZeroCopy>(&mut self, values: &[V]) -> Result<()> {
        helpers::check_no_padding::<V>();
        if V::NO_PADDING_BYTES {
            self.write_all(helpers::bytes_of(values))
        } else {
            helpers::write_clearing_padding(values, self.pos(), |bytes| self.write_all(bytes))
        }
    }
}

/// The zeros written as padding.
const ZEROS: [u8; 64] = [0; 64];

/// Writes the given number of zeros.
#[cold]
#[inline(never)]
pub(super) fn write_zeros(backend: &mut impl WriteNoStd, mut len: usize) -> Result<()> {
    while len > 0 {
        let chunk = len.min(ZEROS.len());
        backend.write_all(&ZEROS[..chunk])?;
        len -= chunk;
    }
    Ok(())
}

impl<F: WriteNoStd> WriteWithNames for WriterWithPos<'_, F> {}
