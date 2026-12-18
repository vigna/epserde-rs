/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! A reader keeping track of the current position.

use crate::prelude::*;
use core::marker::PhantomData;

use super::mode::sealed;
use super::{Checked, Mode, ReadNoStd, Unchecked};

/// A wrapper for a [`ReadNoStd`] that implements [`ReadWithPos`]
/// by keeping track of the current position.
#[derive(Debug)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
pub struct ReaderWithPos<'a, F, M: Mode = Checked> {
    /// What we actually read from
    backend: &'a mut F,
    /// How many bytes we have read from the start
    pos: usize,
    /// A hint on the length of the input, if available (see
    /// [`ReadWithPos::__remaining_hint`]).
    len: Option<usize>,
    /// The mode of the backend (see [`ReadWithPos::is_checked`]).
    _mode: PhantomData<M>,
}

impl<'a, F: ReadNoStd> ReaderWithPos<'a, F, Checked> {
    /// Creates a new [`ReaderWithPos`] in checked mode on top of a generic
    /// [`ReadNoStd`].
    #[inline(always)]
    pub const fn new(backend: &'a mut F) -> Self {
        Self::in_mode(backend, None)
    }
}

impl<'a, F: ReadNoStd> ReaderWithPos<'a, F, Unchecked> {
    /// Creates a new [`ReaderWithPos`] in unchecked mode on top of a generic
    /// [`ReadNoStd`].
    ///
    /// # Safety
    ///
    /// The code reading from the backend, and from the backends [created from
    /// it], performs no validation, and passes uninitialized buffers to the
    /// method [`read_exact`] of `backend`: see the [safety section] of the
    /// documentation of [`Deserialize`].
    ///
    /// [created from it]: ReadWithPos::reader_in_mode
    /// [`read_exact`]: ReadNoStd::read_exact
    /// [safety section]: super::Deserialize#safety
    /// [`Deserialize`]: super::Deserialize
    #[inline(always)]
    pub const unsafe fn new_unchecked(backend: &'a mut F) -> Self {
        Self::in_mode(backend, None)
    }
}

impl<'a, F: ReadNoStd, M: Mode> ReaderWithPos<'a, F, M> {
    /// Creates a new [`ReaderWithPos`] in the mode `M` on top of a generic
    /// [`ReadNoStd`] containing about `len` bytes, if available (see
    /// [`ReadWithPos::__remaining_hint`]).
    ///
    /// This function must remain private to the crate, as it creates backends
    /// in unchecked mode without any promise: who invokes it must have
    /// received one, or must create a backend in checked mode.
    #[inline(always)]
    pub(crate) const fn in_mode(backend: &'a mut F, len: Option<usize>) -> Self {
        Self {
            backend,
            pos: 0,
            len,
            _mode: PhantomData,
        }
    }
}

impl<F: ReadNoStd, M: Mode> ReadNoStd for ReaderWithPos<'_, F, M> {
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

impl<F: ReadNoStd, M: Mode> sealed::SealedBackend for ReaderWithPos<'_, F, M> {}

impl<F: ReadNoStd, M: Mode> ReadWithPos for ReaderWithPos<'_, F, M> {
    type Mode = M;

    fn pos(&self) -> usize {
        self.pos
    }

    #[inline(always)]
    fn slice_in_mode<'b>(&self, data: &'b [u8]) -> SliceWithPos<'b, M> {
        SliceWithPos::in_mode(data)
    }

    #[inline(always)]
    fn reader_in_mode<'b, G: ReadNoStd>(&self, reader: &'b mut G) -> ReaderWithPos<'b, G, M> {
        ReaderWithPos::in_mode(reader, None)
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
