/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! A reader keeping track of the current position.

use crate::prelude::*;

use super::ReadNoStd;

/// A wrapper for a [`ReadNoStd`] that implements [`ReadWithPos`]
/// by keeping track of the current position.
#[derive(Debug)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
pub struct ReaderWithPos<'a, F> {
    /// What we actually read from
    backend: &'a mut F,
    /// How many bytes we have read from the start
    pos: usize,
    /// Whether the backend is in checked mode (see
    /// [`ReadWithPos::is_checked`]).
    checked: bool,
    /// A hint on the length of the input, if available (see
    /// [`ReadWithPos::__remaining_hint`]).
    len: Option<usize>,
}

impl<'a, F: ReadNoStd> ReaderWithPos<'a, F> {
    /// Creates a new [`ReaderWithPos`] on top of a generic [`ReadNoStd`].
    #[inline(always)]
    pub const fn new(backend: &'a mut F) -> Self {
        Self {
            backend,
            pos: 0,
            checked: false,
            len: None,
        }
    }

    /// Creates a new [`ReaderWithPos`] in checked mode on top of a generic
    /// [`ReadNoStd`].
    ///
    /// Hand-written deserialization code that, while deserializing in checked
    /// mode, creates a backend (e.g., for part of its input) must create it in
    /// checked mode: see [`ReadWithPos::is_checked`].
    #[inline(always)]
    pub const fn new_checked(backend: &'a mut F) -> Self {
        Self::new_checked_with_hint(backend, None)
    }

    /// Creates a new [`ReaderWithPos`] in checked mode on top of a generic
    /// [`ReadNoStd`] containing about `len` bytes, if available (see
    /// [`ReadWithPos::__remaining_hint`]).
    #[inline(always)]
    pub(crate) const fn new_checked_with_hint(backend: &'a mut F, len: Option<usize>) -> Self {
        Self {
            backend,
            pos: 0,
            checked: true,
            len,
        }
    }
}

impl<F: ReadNoStd> ReadNoStd for ReaderWithPos<'_, F> {
    #[inline(always)]
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()> {
        self.backend.read_exact(buf)?;
        // Checked arithmetic: on a stream longer than usize::MAX bytes (e.g.,
        // a file on a 32-bit target) a wrapped position would corrupt padding
        // computations, mirroring WriterWithPos.
        //
        // We do not use ok_or because it would build and drop an error at each
        // read, which is much slower.
        let Some(pos) = self.pos.checked_add(buf.len()) else {
            return Err(deser::Error::ReadError);
        };
        self.pos = pos;
        Ok(())
    }
}

impl<F: ReadNoStd> ReadWithPos for ReaderWithPos<'_, F> {
    fn pos(&self) -> usize {
        self.pos
    }

    #[inline(always)]
    fn is_checked(&self) -> bool {
        self.checked
    }

    #[inline(always)]
    fn __remaining_hint(&self) -> Option<usize> {
        self.len.map(|len| len.saturating_sub(self.pos))
    }

    fn align<T: PadTo>(&mut self) -> deser::Result<()> {
        // The data is copied, so there is no address to check
        self.skip_padding::<T>()
    }

    fn skip_padding<T: PadTo>(&mut self) -> deser::Result<()> {
        // Skip bytes as needed
        let mut padding = crate::pad_align_to(self.pos, T::PAD_TO);
        let mut buf = [0u8; 64];
        while padding > 0 {
            let n = padding.min(buf.len());
            self.read_exact(&mut buf[..n])?;
            padding -= n;
        }
        Ok(())
    }
}
