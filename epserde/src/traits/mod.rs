/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits describing types: their copy type ([`CopyType`], [`ZeroCopy`], and
//! [`DeepCopy`]), their type and alignment hashes ([`TypeHash`] and
//! [`AlignHash`], computed with a [`CryptoHasher`] and the functions
//! [`hash_str`] and [`hash_usize`]), and the boundary zero-copy data is padded
//! to ([`PadTo`]).
//!
//! If you use the procedural macro [`Epserde`], you do not need to worry about
//! these traits, as they will be implemented for you.
//!
//! [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html

mod type_info;
pub use type_info::*;

mod copy_type;
pub use copy_type::*;
