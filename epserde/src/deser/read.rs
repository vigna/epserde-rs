/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! No-std support for reading while keeping track of the current position.

use crate::prelude::*;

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

/// A trait for [`ReadNoStd`] that also keeps track of the current position.
///
/// This is needed because the [`Read`] trait doesn't have a `seek` method and
/// [`std::io::Seek`] would be a requirement much stronger than needed.
///
/// [`Read`]: https://doc.rust-lang.org/std/io/trait.Read.html
/// [`std::io::Seek`]: https://doc.rust-lang.org/std/io/trait.Seek.html
pub trait ReadWithPos: ReadNoStd + Sized {
    /// Returns the current position.
    fn pos(&self) -> usize;

    /// Skips the padding to the next multiple of [`PadTo::PAD_TO`] of `T`,
    /// and checks that the data at the resulting position can be referenced
    /// as a `T`.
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

    /// Returns whether the backend is in checked mode.
    ///
    /// In checked mode, deserialization validates strings and values whose type
    /// has invalid bit patterns (e.g., [`bool`] or [`char`]), also when they
    /// are zero-copy data (see [`CopyType::is_valid_bits`]), and never passes
    /// uninitialized memory to [`ReadNoStd::read_exact`]. The checked methods of
    /// [`Deserialize`] use backends in checked mode.
    ///
    /// The default implementation returns false: a backend wrapping another
    /// backend must forward this method, so that the code it is passed to
    /// validates data in checked mode. Likewise, hand-written deserialization
    /// code that, while deserializing in checked mode, creates a backend
    /// (e.g., for part of its input) must create it in checked mode, with
    /// [`SliceWithPos::new_checked`] or [`ReaderWithPos::new_checked`].
    ///
    /// [`SliceWithPos::new_checked`]: https://docs.rs/epserde/latest/epserde/deser/slice_with_pos/struct.SliceWithPos.html#method.new_checked
    /// [`ReaderWithPos::new_checked`]: https://docs.rs/epserde/latest/epserde/deser/reader_with_pos/struct.ReaderWithPos.html#method.new_checked
    /// [`Deserialize`]: crate::deser::Deserialize
    /// [`CopyType::is_valid_bits`]: crate::traits::CopyType::is_valid_bits
    #[inline(always)]
    fn is_checked(&self) -> bool {
        false
    }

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
    ///
    /// The default implementation returns `None`.
    #[doc(hidden)]
    #[inline(always)]
    fn __remaining_hint(&self) -> Option<usize> {
        None
    }
}
