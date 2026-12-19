/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! No-std support for reading while keeping track of the current position.

use crate::prelude::*;

/// The trait sealing [`ReadWithPos`], which is implemented by the types of this
/// crate only.
pub(crate) mod sealed {
    /// Seals [`ReadWithPos`](super::ReadWithPos).
    pub trait SealedBackend {}
}

/// [`std::io::Read`]-like trait for deserialization that does not depend on
/// [`std`].
///
/// In an [`std`] context, the user does not need to use directly this trait as
/// we provide a blanket implementation that implements [`ReadNoStd`] for all
/// types that implement [`std::io::Read`]. In particular, in such a context you
/// can use [`std::io::Cursor`] or [`AlignedCursor`] for full-copy
/// deserialization from memory.
///
/// [`std::io::Read`]: https://doc.rust-lang.org/std/io/trait.Read.html
/// [`std`]: https://doc.rust-lang.org/std/
/// [`std::io::Cursor`]: https://doc.rust-lang.org/std/io/struct.Cursor.html
pub trait ReadNoStd {
    /// See [`read_exact`] for more details.
    ///
    /// [`read_exact`]: https://doc.rust-lang.org/std/io/trait.Read.html#method.read_exact
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()>;
}

#[cfg(feature = "std")]
use std::io::Read;
#[cfg(feature = "std")]
impl<W: Read> ReadNoStd for W {
    #[inline(always)]
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()> {
        // A truncated input maps to ReadError, so truncation surfaces as the
        // same variant on all deserialization paths; other I/O failures keep
        // their cause in IoError.
        Read::read_exact(self, buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                deser::Error::ReadError
            } else {
                deser::Error::IoError(e)
            }
        })
    }
}

#[cfg(not(feature = "std"))]
/// Byte slices are readers consuming themselves from the front, mirroring the
/// [`std::io::Read`] implementation for `&[u8]`. This impl is gated like the
/// [`ReadNoStd`] impl for [`AlignedCursor`]: when `std` is available, byte
/// slices are covered by the blanket implementation, and a second
/// implementation would conflict with it.
///
/// [`std::io::Read`]: https://doc.rust-lang.org/std/io/trait.Read.html
impl ReadNoStd for &[u8] {
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()> {
        if self.len() < buf.len() {
            return Err(deser::Error::ReadError);
        }
        let (head, tail) = self.split_at(buf.len());
        buf.copy_from_slice(head);
        *self = tail;
        Ok(())
    }
}

/// A trait for [`ReadNoStd`] that also keeps track of the current position,
/// and has a [mode].
///
/// This is needed because the [`Read`] trait doesn't have a `seek` method and
/// [`std::io::Seek`] would be a requirement much stronger than needed.
///
/// The mode, checked or unchecked, is the constant [`CHECKED`], and it is part of
/// the type of the backend: thus, the code generated for a mode contains no test
/// of the mode, and nothing of the other mode.
///
/// The trait is implemented by [`SliceWithPos`] and [`ReaderWithPos`] only:
/// deserialization code trusts the mode of the backend it receives, and a
/// backend in [unchecked mode] exists only because someone made the promise
/// that mode relies upon.
///
/// [mode]: ReadWithPos::CHECKED
/// [unchecked mode]: ReadWithPos::CHECKED
/// [`CHECKED`]: ReadWithPos::CHECKED
/// [`ReaderWithPos`]: super::ReaderWithPos
/// [`Read`]: https://doc.rust-lang.org/std/io/trait.Read.html
/// [`std::io::Seek`]: https://doc.rust-lang.org/std/io/trait.Seek.html
pub trait ReadWithPos: ReadNoStd + Sized + sealed::SealedBackend {
    /// The mode of the backend: `true` for checked mode, `false` for unchecked
    /// mode.
    ///
    /// In checked mode, deserialization validates strings and values whose type
    /// has invalid bit patterns (e.g., [`bool`] or [`char`]), also when they are
    /// zero-copy data referenced in place (see [`ZeroCopy::is_valid_bits`]), and
    /// never passes uninitialized memory to [`ReadNoStd::read_exact`]: the code
    /// is sound on every input. This is the mode of the backends created by
    /// [`SliceWithPos::new`] and [`ReaderWithPos::new`], and the default mode of
    /// the types of the backends.
    ///
    /// In unchecked mode the same code performs no validation, and its soundness
    /// depends on the [promise] made by whoever created the backend. A backend
    /// in this mode exists only because someone invoked an unsafe function
    /// ([`SliceWithPos::new_unchecked`], [`ReaderWithPos::new_unchecked`], or a
    /// deserialization method whose name ends with `_unchecked`).
    ///
    /// [`ZeroCopy::is_valid_bits`]: crate::traits::ZeroCopy::is_valid_bits
    /// [`ReaderWithPos::new`]: super::ReaderWithPos::new
    /// [`ReaderWithPos::new_unchecked`]: super::ReaderWithPos::new_unchecked
    /// [promise]: super::Deserialize#safety
    const CHECKED: bool;

    /// The type of the backends returned by [`slice_in_mode`].
    ///
    /// [`slice_in_mode`]: ReadWithPos::slice_in_mode
    type SliceBackend<'b>: ReadWithPos;

    /// The type of the backends returned by [`reader_in_mode`].
    ///
    /// [`reader_in_mode`]: ReadWithPos::reader_in_mode
    type ReaderBackend<'b, F: ReadNoStd + 'b>: ReadWithPos;

    /// Returns whether the backend is in checked mode, that is, the constant
    /// [`CHECKED`].
    ///
    /// [`CHECKED`]: ReadWithPos::CHECKED
    #[inline(always)]
    fn is_checked(&self) -> bool {
        Self::CHECKED
    }

    /// Returns the current position.
    fn pos(&self) -> usize;

    /// Skips the padding to the next multiple of [`PadTo::PAD_TO`] of `T`,
    /// and checks the address of the data at the resulting position.
    ///
    /// This method is for code that is about to reference the data: if the
    /// backend is a slice, it returns an [alignment error] when the address
    /// of the data is not a multiple of [`PadTo::PAD_TO`] of `T`. Code that
    /// is about to copy the data uses [`skip_padding`].
    ///
    /// [alignment error]: deser::Error::AlignmentError
    /// [`skip_padding`]: ReadWithPos::skip_padding
    fn align<T: PadTo>(&mut self) -> deser::Result<()>;

    /// Skips the padding to the next multiple of [`PadTo::PAD_TO`] of `T`.
    ///
    /// This method is for code that is about to copy the data, which can be
    /// at any address. Code that is about to reference the data uses
    /// [`align`].
    ///
    /// [`align`]: ReadWithPos::align
    fn skip_padding<T: PadTo>(&mut self) -> deser::Result<()>;

    /// Returns a backend reading from `data` in the mode of this backend.
    ///
    /// Deserialization code that creates a backend (e.g., for part of its
    /// input) uses this method, or [`reader_in_mode`], so that the data is
    /// read in the mode of the backend the code was given.
    ///
    /// [`reader_in_mode`]: ReadWithPos::reader_in_mode
    fn slice_in_mode<'b>(&self, data: &'b [u8]) -> Self::SliceBackend<'b>;

    /// Returns a backend reading from `reader` in the mode of this backend.
    ///
    /// Deserialization code that creates a backend (e.g., for part of its
    /// input) uses this method, or [`slice_in_mode`], so that the data is
    /// read in the mode of the backend the code was given.
    ///
    /// [`slice_in_mode`]: ReadWithPos::slice_in_mode
    fn reader_in_mode<'b, F: ReadNoStd>(&self, reader: &'b mut F) -> Self::ReaderBackend<'b, F>;

    /// Returns a hint on the number of bytes left in the backend, if
    /// available.
    ///
    /// In checked mode, the hint bounds the memory allocated at once for a
    /// vector whose length is read from the input, so that a vector fitting
    /// in the hint is allocated at once, and memory usage is still
    /// proportional to the length of the input. The hint is used only for
    /// this purpose: a wrong hint (e.g., the length of a file that is growing)
    /// changes how memory is allocated, but not the result of
    /// deserialization.
    #[doc(hidden)]
    fn __remaining_hint(&self) -> Option<usize>;
}
