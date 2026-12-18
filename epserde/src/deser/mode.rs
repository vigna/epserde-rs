/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The mode of a deserialization backend.

/// The traits sealing [`Mode`] and [`ReadWithPos`], which are implemented by
/// the types of this crate only.
///
/// [`ReadWithPos`]: super::ReadWithPos
pub(crate) mod sealed {
    /// Seals [`Mode`](super::Mode).
    pub trait SealedMode {}
    /// Seals [`ReadWithPos`](crate::deser::ReadWithPos).
    pub trait SealedBackend {}
}

/// The mode of a deserialization backend, which is part of the type of the
/// backend ([`SliceWithPos`] or [`ReaderWithPos`]).
///
/// It has only two implementations, [`Checked`] and [`Unchecked`].
///
/// In checked mode, deserialization validates strings and values whose type
/// has invalid bit patterns (e.g., [`bool`] or [`char`]), also when they are
/// zero-copy data referenced in place (see [`ZeroCopy::is_valid_bits`]), and
/// never passes uninitialized memory to [`ReadNoStd::read_exact`]: the code is
/// sound on every input. In unchecked mode the same code performs no
/// validation, and its soundness depends on the [promise] made by whoever
/// created the backend.
///
/// As the mode is a constant of the type of the backend, the code generated
/// for a mode contains no test of the mode, and nothing of the other mode.
///
/// [`SliceWithPos`]: super::SliceWithPos
/// [`ReaderWithPos`]: super::ReaderWithPos
/// [`ReadNoStd::read_exact`]: super::ReadNoStd::read_exact
/// [`ZeroCopy::is_valid_bits`]: crate::traits::ZeroCopy::is_valid_bits
/// [promise]: super::Deserialize#safety
pub trait Mode: sealed::SealedMode + 'static {
    /// `true` for [`Checked`], `false` for [`Unchecked`].
    const CHECKED: bool;
}

/// The [`Mode`] of the backends that validate what they read.
///
/// This is the mode of the backends created by [`SliceWithPos::new`] and
/// [`ReaderWithPos::new`], and the default mode of the types of the backends.
///
/// [`SliceWithPos::new`]: super::SliceWithPos::new
/// [`ReaderWithPos::new`]: super::ReaderWithPos::new
#[derive(Debug, Clone, Copy)]
pub struct Checked;

impl sealed::SealedMode for Checked {}

impl Mode for Checked {
    const CHECKED: bool = true;
}

/// The [`Mode`] of the backends that perform no validation.
///
/// A backend in this mode exists only because someone invoked an unsafe
/// function ([`SliceWithPos::new_unchecked`], [`ReaderWithPos::new_unchecked`],
/// or a deserialization method whose name ends with `_unchecked`), and thereby
/// made the [promise] the deserialization code relies upon.
///
/// [`SliceWithPos::new_unchecked`]: super::SliceWithPos::new_unchecked
/// [`ReaderWithPos::new_unchecked`]: super::ReaderWithPos::new_unchecked
/// [promise]: super::Deserialize#safety
#[derive(Debug, Clone, Copy)]
pub struct Unchecked;

impl sealed::SealedMode for Unchecked {}

impl Mode for Unchecked {
    const CHECKED: bool = false;
}
