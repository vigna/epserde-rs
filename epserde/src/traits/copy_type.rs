/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits to mark types as zero-copy or deep-copy.

use crate::{
    deser::{DeserEpsInner, DeserFullInner},
    prelude::PadTo,
    ser::SerInner,
    traits::{AlignHash, TypeHash},
};
use core::mem::MaybeUninit;
use sealed::sealed;

/// Sealed trait used to select whether a type is zero-copy or deep-copy.
///
/// It has only two implementations, [`Zero`] and [`Deep`].
///
/// In the first case, the type can be serialized from memory and deserialized
/// to memory as a sequence of bytes; in the second case, one has to
/// (de)serialize the type field by field.
#[sealed]
pub trait CopySelector {}
/// An implementation of [`CopySelector`] specifying that a type is zero-copy.
pub struct Zero {}

#[sealed]
impl CopySelector for Zero {}

/// An implementation of [`CopySelector`] specifying that a type is deep-copy.
pub struct Deep {}

#[sealed]
impl CopySelector for Deep {}

/// Trait specifying whether a type is zero-copy or deep-copy.
///
/// The trait comes in two flavors: `CopyType<Copy=Zero>` and
/// `CopyType<Copy=Deep>`. To these flavors correspond two dependent traits:
/// [`ZeroCopy`], an unsafe trait specifying how the bytes of a zero-copy type
/// are validated and where its padding is, and [`DeepCopy`], a marker trait
/// that is automatically implemented.
///
/// You should not implement this trait manually, but rather use the provided
/// [derive macro].
///
/// We use this trait to implement a different behavior for [`ZeroCopy`] and
/// [`DeepCopy`] types, in particular on arrays, vectors, and boxed slices,
/// [working around the bug that prevents the compiler from understanding that
/// implementations for the two flavors of `CopySelector` are mutually
/// exclusive].
///
/// Since we cannot use negative trait bounds, every type that is used as the
/// element type of an array, a vector, a boxed slice, or a slice must implement
/// either [`ZeroCopy`] or [`DeepCopy`]. In the first case, vectors and boxed
/// slices can be ε-copy deserialized using a reference to a slice. In the
/// second case, vectors and boxed slices will be deserialized element by
/// element, and the result will be a newly allocated vector or boxed slice of
/// deserialized elements. If you do not implement either of these traits, the
/// type will not be serializable inside sequences.
///
/// If you use the provided derive macros, all this logic will be hidden from
/// you. You'll just have to add `#[epserde(zero_copy)]` to your types (if you
/// want them to be zero-copy) and ε-serde will do the rest.
///
/// [derive macro]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [working around the bug that prevents the compiler from understanding that implementations for the two flavors of `CopySelector` are mutually exclusive]: https://github.com/rust-lang/rfcs/pull/1672#issuecomment-1405377983
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the element type of a sequence (vector, boxed slice, slice, or array) or the type of a field of a zero-copy type (e.g., of a tuple), as it does not implement `CopyType`",
    label = "`{Self}` does not implement `CopyType`",
    note = "types deriving `Epserde` implement `CopyType`; `Box`, `Rc`, and `Arc` do not, as serialization erases them: use the type they wrap",
    note = "if `{Self}` is a type parameter, restrict it with `ZeroCopy` or `DeepCopy`"
)]
pub trait CopyType: Sized {
    /// [`Zero`] for zero-copy types, [`Deep`] for deep-copy types.
    type Copy: CopySelector;
}

/// Trait for zero-copy types, which are serialized by writing their memory
/// representation, and ε-copy deserialized as references to the serialized
/// data (primitive types, nonzero integers, and the zero-sized types of the
/// standard library are instead copied).
///
/// A zero-copy type is a [`Copy`] type with a fixed memory layout that does not
/// contain any reference (in particular, it has `'static` lifetime); for
/// structures, a fixed memory layout requires `repr(C)`. Vectors and boxed
/// slices of a zero-copy type `T` can be ε-copy deserialized using a reference
/// to a slice of `T`.
///
/// The trait specifies which bit patterns are valid values of the type (see
/// [`ANY_BITS`] and [`is_valid_bits`]) and where its padding bytes are (see
/// [`NO_PADDING_BYTES`] and [`clear_padding_bytes`]).
///
/// You should not implement this trait manually, but rather use the provided
/// [derive macro] with the attribute `#[epserde(zero_copy)]`, which generates
/// the items of the trait and checks at compile time the conditions of the
/// section [Safety](#safety) that can be checked.
///
/// Note that we require `SerInner<SerType = Self>` but just `DeserEpsInner` and
/// not, say, `Deser<Type<'_> = &Self>`, which would be natural for
/// user-defined zero-copy types, because primitive types, nonzero integers, and
/// standard zero-copy zero-sized types such as `()` and `PhantomData` have
/// deserialization type `Self`.
///
/// # Safety
///
/// The [derive macro] generates a correct implementation, as it requires that
/// the type is `repr(C)` and that the types of all its fields implement this
/// trait, which excludes, e.g., references: using it needs no `unsafe` code.
///
/// The author of a manual implementation must guarantee that:
///
/// - the type has a fixed memory layout and does not contain references, which
///   cannot be checked by the compiler;
///
/// - the type is inhabited, as checked deserialization does not validate the
///   values of zero-sized types;
///
/// - [`is_valid_bits`] returns `true` only on the representation of valid
///   values, for every slice of bytes at any address, and [`ANY_BITS`] is
///   `true` only if every bit pattern is a valid value, as checked
///   deserialization creates values, and references to values, from the bytes
///   these items accept;
///
/// - [`NO_PADDING_BYTES`] is `true` only if the type has no padding, and
///   [`clear_padding_bytes`] writes a zero at the position of each padding
///   byte, and does not write uninitialized bytes, as otherwise serialization
///   would read uninitialized bytes.
///
/// The trait has also hidden items, used by the code generated by the derive
/// macro, which manual implementations must not define.
///
/// [`ANY_BITS`]: ZeroCopy::ANY_BITS
/// [`is_valid_bits`]: ZeroCopy::is_valid_bits
/// [`NO_PADDING_BYTES`]: ZeroCopy::NO_PADDING_BYTES
/// [`clear_padding_bytes`]: ZeroCopy::clear_padding_bytes
/// [derive macro]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not zero-copy, as it does not implement `ZeroCopy`",
    label = "`{Self}` does not implement `ZeroCopy`",
    note = "types deriving `Epserde` are zero-copy only if they are declared as such with `#[epserde(zero_copy)]`; `Option`, `Vec`, and `String` are always deep-copy",
    note = "if `{Self}` is deep-copy, a type with a field of type `{Self}` must be deep-copy, too",
    note = "if `{Self}` is a type parameter, restrict it with `ZeroCopy`"
)]
pub unsafe trait ZeroCopy:
    CopyType<Copy = Zero>
    + Copy
    + SerInner<SerType = Self>
    + DeserFullInner
    + DeserEpsInner
    + TypeHash
    + AlignHash
    + PadTo
    + 'static
{
    /// Whether every bit pattern of [`size_of::<Self>()`] bytes is a valid
    /// value of this type.
    ///
    /// Checked deserialization validates with [`is_valid_bits`] the zero-copy
    /// values it reads or references in place, unless this constant is `true`,
    /// in which case the method is never called; the constant is also used by
    /// the constant [`NO_BIT_SCAN`] of the trait `SerInner`. The soundness of
    /// checked deserialization of zero-copy types relies on these two items
    /// being correct.
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`is_valid_bits`]: ZeroCopy::is_valid_bits
    /// [`NO_BIT_SCAN`]: crate::ser::SerInner::NO_BIT_SCAN
    const ANY_BITS: bool;

    /// Returns whether `bytes`, whose length is a multiple of
    /// [`size_of::<Self>()`], is the representation of a sequence of valid
    /// values of this type.
    ///
    /// The bytes contain zero or more consecutive values: checked
    /// deserialization validates in a single call a value, or all the elements
    /// of a sequence, so implementations can validate many values at once
    /// (e.g., without branches, so that the compiler can vectorize the code).
    /// An implementation validating a value at a time can iterate on
    /// [`chunks_exact(size_of::<Self>())`], if the size of the type is not zero
    /// (values of zero-sized zero-copy types are always valid).
    ///
    /// The bytes can be at any address, so they must be read as bytes (e.g.,
    /// with [`from_ne_bytes`] or [`read_unaligned`]), and never through a
    /// reference to a value or an aligned read of a type with alignment larger
    /// than one. Padding bytes can have any value, and are not inspected. A
    /// type for which [`ANY_BITS`] is `true` returns `true`.
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`chunks_exact(size_of::<Self>())`]: slice::chunks_exact
    /// [`from_ne_bytes`]: u32::from_ne_bytes
    /// [`read_unaligned`]: core::ptr::read_unaligned
    /// [`ANY_BITS`]: ZeroCopy::ANY_BITS
    fn is_valid_bits(bytes: &[u8]) -> bool;

    /// Whether the memory representation of the values of this type contains no
    /// padding bytes, also inside their fields.
    ///
    /// Padding bytes are uninitialized, so they cannot be written by
    /// serialization: if this constant is `true`, values are serialized by
    /// writing directly their memory representation; if it is `false`, they are
    /// first copied to a buffer, where padding bytes are replaced with zeros by
    /// [`clear_padding_bytes`].
    ///
    /// This constant concerns the bytes of the type itself: the constant
    /// [`NO_PADDING`] of [`SerInner`] is defined for all types, and concerns
    /// also the zero-copy values that a deep-copy type contains (e.g., the
    /// elements of a vector). For a zero-copy type the two constants must have
    /// the same value, which is checked at compile time where values of the
    /// type are serialized.
    ///
    /// [`clear_padding_bytes`]: ZeroCopy::clear_padding_bytes
    /// [`NO_PADDING`]: crate::ser::SerInner::NO_PADDING
    /// [`SerInner`]: crate::ser::SerInner
    const NO_PADDING_BYTES: bool;

    /// Replaces with zeros the padding bytes in a copy of the memory
    /// representation of this value.
    ///
    /// The method must write a zero at the position of each padding byte of
    /// this value, including the padding bytes of its fields, and leave the
    /// other bytes unchanged. It is called only if [`NO_PADDING_BYTES`] is
    /// `false`, so a type without padding can implement it with an empty body.
    ///
    /// # Panics
    ///
    /// The method might panic if `bytes` is shorter than
    /// [`size_of::<Self>()`].
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`NO_PADDING_BYTES`]: ZeroCopy::NO_PADDING_BYTES
    fn clear_padding_bytes(&self, bytes: &mut [MaybeUninit<u8>]);

    /// The number of padding kinds of this type, or zero if it is unknown.
    ///
    /// Two values have the same padding kind only if their padding bytes are at
    /// the same positions: for example, all values of a structure without enums
    /// have the same kind, and the kind of an enum depends on the variant.
    /// Kinds are used to clear padding faster.
    #[doc(hidden)]
    const __PADDING_KINDS: usize = 0;

    /// Returns the padding kind of this value, which must be smaller than
    /// `__PADDING_KINDS`, unless the latter is zero.
    #[doc(hidden)]
    #[inline(always)]
    fn __padding_kind(&self) -> usize {
        0
    }

    /// Replaces with zeros the padding bytes of a value of given padding kind,
    /// as [`clear_padding_bytes`]. It is called only if [`NO_PADDING_BYTES`] is
    /// `false` and `__PADDING_KINDS` is not zero.
    ///
    /// [`clear_padding_bytes`]: ZeroCopy::clear_padding_bytes
    /// [`NO_PADDING_BYTES`]: ZeroCopy::NO_PADDING_BYTES
    #[doc(hidden)]
    fn __clear_padding_of_kind(kind: usize, bytes: &mut [MaybeUninit<u8>]) {
        let _ = (kind, bytes);
        unreachable!("the number of padding kinds is unknown");
    }
}

/// Defines the items [`ZeroCopy::ANY_BITS`] and [`ZeroCopy::is_valid_bits`] of
/// a type for which every bit pattern is a valid value.
macro_rules! any_bits {
    () => {
        const ANY_BITS: bool = true;

        #[inline(always)]
        fn is_valid_bits(_bytes: &[u8]) -> bool {
            true
        }
    };
}
pub(crate) use any_bits;

/// Defines the items [`ZeroCopy::NO_PADDING_BYTES`] and
/// [`ZeroCopy::clear_padding_bytes`] of a type without padding.
macro_rules! no_padding_bytes {
    () => {
        const NO_PADDING_BYTES: bool = true;

        #[inline(always)]
        fn clear_padding_bytes(&self, _bytes: &mut [::core::mem::MaybeUninit<u8>]) {}
    };
}
pub(crate) use no_padding_bytes;

/// Marker trait for deep-copy types. You cannot implement this trait directly:
/// you rather implement the traits on which it depends, and then it is
/// automatically implemented by a blanket implementation.
///
/// Note that we require `SerInner` but no deserialization trait to make the
/// serialization of undeserializable types possible (for example, types
/// containing a `SerIter` field).
pub trait DeepCopy: CopyType<Copy = Deep> + SerInner<SerType: TypeHash + AlignHash> {}

impl<T: CopyType<Copy = Deep> + SerInner<SerType: TypeHash + AlignHash>> DeepCopy for T {}
