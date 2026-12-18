/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The mode of a backend is part of its type.

use anyhow::Result;
use epserde::deser::{ReadNoStd, ReaderWithPos};
use epserde::prelude::*;

#[test]
fn test_mode_of_backends() -> Result<()> {
    let bytes = [0_u8; 4];
    assert!(SliceWithPos::new(&bytes).is_checked());
    // SAFETY: nothing is read from the backend
    assert!(!unsafe { SliceWithPos::new_unchecked(&bytes) }.is_checked());
    let mut reader = &bytes[..];
    assert!(ReaderWithPos::new(&mut reader).is_checked());
    let mut reader = &bytes[..];
    // SAFETY: nothing is read from the backend
    assert!(!unsafe { ReaderWithPos::new_unchecked(&mut reader) }.is_checked());
    Ok(())
}

#[test]
fn test_backends_in_the_same_mode() -> Result<()> {
    let bytes = [0_u8; 4];
    let checked = SliceWithPos::new(&bytes);
    assert!(checked.slice_in_mode(&bytes).is_checked());
    let mut reader = &bytes[..];
    assert!(checked.reader_in_mode(&mut reader).is_checked());
    // SAFETY: nothing is read from the backend
    let unchecked = unsafe { SliceWithPos::new_unchecked(&bytes) };
    assert!(!unchecked.slice_in_mode(&bytes).is_checked());
    let mut reader = &bytes[..];
    assert!(!unchecked.reader_in_mode(&mut reader).is_checked());
    Ok(())
}

/// The mode of a backend is a constant of its type.
const fn mode_of<B: ReadWithPos>(_backend: &B) -> bool {
    <B::Mode as Mode>::CHECKED
}

#[test]
fn test_mode_is_a_constant() -> Result<()> {
    const { assert!(<Checked as Mode>::CHECKED) };
    const { assert!(!<Unchecked as Mode>::CHECKED) };
    let bytes = [0_u8; 4];
    let checked: SliceWithPos<'_, Checked> = SliceWithPos::new(&bytes);
    assert!(mode_of(&checked));
    // The default mode of the types of the backends is the checked one
    let default: SliceWithPos<'_> = SliceWithPos::new(&bytes);
    assert!(mode_of(&default));
    // SAFETY: nothing is read from the backend
    let unchecked: SliceWithPos<'_, Unchecked> = unsafe { SliceWithPos::new_unchecked(&bytes) };
    assert!(!mode_of(&unchecked));
    let mut reader = &bytes[..];
    let reader: ReaderWithPos<'_, &[u8]> = ReaderWithPos::new(&mut reader);
    assert!(mode_of(&reader));
    Ok(())
}

#[test]
fn test_backends_read_in_both_modes() -> Result<()> {
    let bytes = [1_u8, 2, 3, 4];
    let mut buf = [0_u8; 2];
    let mut checked = SliceWithPos::new(&bytes);
    checked.read_exact(&mut buf)?;
    assert_eq!(buf, [1, 2]);
    assert_eq!(checked.pos(), 2);
    // SAFETY: the bytes are read as bytes
    let mut unchecked = unsafe { SliceWithPos::new_unchecked(&bytes) };
    unchecked.read_exact(&mut buf)?;
    assert_eq!(buf, [1, 2]);
    assert_eq!(unchecked.pos(), 2);
    let mut reader = &bytes[..];
    // SAFETY: the bytes are read as bytes
    let mut unchecked = unsafe { ReaderWithPos::new_unchecked(&mut reader) };
    unchecked.read_exact(&mut buf)?;
    assert_eq!(buf, [1, 2]);
    assert_eq!(unchecked.pos(), 2);
    Ok(())
}

#[test]
fn test_inner_methods_follow_the_mode() -> Result<()> {
    // An invalid value is an error for the backends in checked mode
    let bytes = [2_u8];
    assert!(bool::_deser_full_inner(&mut SliceWithPos::new(&bytes)).is_err());
    assert!(bool::_deser_eps_inner(&mut SliceWithPos::new(&bytes)).is_err());
    let mut reader = &bytes[..];
    assert!(bool::_deser_full_inner(&mut ReaderWithPos::new(&mut reader)).is_err());
    // A valid value is read in both modes
    let bytes = [1_u8];
    assert!(bool::_deser_full_inner(&mut SliceWithPos::new(&bytes))?);
    assert!(bool::_deser_eps_inner(&mut SliceWithPos::new(&bytes))?);
    // SAFETY: the byte is a valid value of type bool
    let mut unchecked = unsafe { SliceWithPos::new_unchecked(&bytes) };
    assert!(bool::_deser_full_inner(&mut unchecked)?);
    // SAFETY: the byte is a valid value of type bool
    let mut unchecked = unsafe { SliceWithPos::new_unchecked(&bytes) };
    assert!(bool::_deser_eps_inner(&mut unchecked)?);
    let mut reader = &bytes[..];
    // SAFETY: the byte is a valid value of type bool, and the reader is a
    // slice, which does not read the buffer it fills
    let mut unchecked = unsafe { ReaderWithPos::new_unchecked(&mut reader) };
    assert!(bool::_deser_full_inner(&mut unchecked)?);
    Ok(())
}
