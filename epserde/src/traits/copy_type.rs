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

/// Internal trait used to select whether a type is zero-copy
/// or deep-copy.
///
/// It has only two implementations, [`Zero`] and [`Deep`].
///
/// In the first case, the type can be serialized from memory and deserialized
/// to memory as a sequence of bytes; in the second case, one has to
/// (de)serialize the type field by field.
#[sealed]
pub trait CopySelector {
    /// `true` for [`Zero`], `false` for [`Deep`].
    const IS_ZERO_COPY: bool;
}
/// An implementation of [`CopySelector`] specifying that a type is zero-copy.
pub struct Zero {}

#[sealed]
impl CopySelector for Zero {
    const IS_ZERO_COPY: bool = true;
}

/// An implementation of [`CopySelector`] specifying that a type is deep-copy.
pub struct Deep {}

#[sealed]
impl CopySelector for Deep {
    const IS_ZERO_COPY: bool = false;
}

/// Trait specifying whether a type is zero-copy or deep-copy.
///
/// The trait comes in two flavors: `CopyType<Copy=Zero>` and
/// `CopyType<Copy=Deep>`. To these flavors correspond two dependent marker
/// traits, [`ZeroCopy`] and [`DeepCopy`], which are automatically implemented.
/// For zero-copy types, the trait also specifies which bit patterns are valid
/// (see [`ANY_BITS`]) and where padding bytes are (see [`NO_PADDING`]).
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
/// For an array of elements of type `T` to be zero-copy serializable and
/// deserializable, `T` must implement `CopyType<Copy=Zero>`. The conditions for
/// this flavor are that `T` is a [copy type], that it has a fixed memory
/// layout, and that it does not contain any reference (in particular, that it
/// has `'static` lifetime). If this happens vectors of `T` or boxed slices of
/// `T` can be ε-copy deserialized using a reference to a slice of `T`.
///
/// You can make zero-copy your own types, but you must ensure that they do not
/// contain references and that they have a fixed memory layout; for structures,
/// this requires `repr(C)`. The derive macros check these conditions at compile
/// time; for manual implementations, they are tracked by the constant
/// [`SerInner::IS_ZERO_COPY`], and serialization will panic if it is false for a
/// zero-copy type.
///
/// Since we cannot use negative trait bounds, every type that is used as a
/// parameter of an array, vector or boxed slice must implement either
/// `CopyType<Copy=Zero>` or `CopyType<Copy=Deep>`. In the latter case,
/// slices will be deserialized element by element, and the result will be a
/// fully deserialized vector or boxed slice. If you do not implement either of
/// these traits, the type will not be serializable inside vectors or boxed
/// slices.
///
/// If you use the provided derive macros all this logic will be hidden from
/// you. You'll just have to add `#[epserde(zero_copy)]` to your structures (if
/// you want them to be zero-copy) and ε-serde will do the rest.
///
/// # Safety
///
/// The trait is unsafe because the user must guarantee that zero-copy types do
/// not contain references, and this cannot be checked by the compiler.
/// Moreover, if a zero-copy type has padding, the constant [`NO_PADDING`] must
/// be `false`, and [`clear_padding`] must write a zero at the position of each
/// padding byte, as otherwise serialization would read uninitialized bytes.
///
/// [`ANY_BITS`]: CopyType::ANY_BITS
/// [`NO_PADDING`]: CopyType::NO_PADDING
/// [`clear_padding`]: CopyType::clear_padding
/// [`SerInner::IS_ZERO_COPY`]: crate::ser::SerInner::IS_ZERO_COPY
/// [derive macro]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [working around the bug that prevents the compiler from understanding that implementations for the two flavors of `CopySelector` are mutually exclusive]: https://github.com/rust-lang/rfcs/pull/1672#issuecomment-1405377983
/// [copy type]: Copy
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the element type of a sequence (vector, boxed slice, slice, or array) or the type of a field of a zero-copy type (e.g., of a tuple), as it does not implement `CopyType`",
    label = "`{Self}` does not implement `CopyType`",
    note = "types deriving `Epserde` implement `CopyType`; `Box`, `Rc`, and `Arc` do not, as serialization erases them: use the type they wrap",
    note = "if `{Self}` is a type parameter, restrict it with `ZeroCopy` or `DeepCopy`"
)]
pub unsafe trait CopyType: Sized {
    /// [`Zero`] for zero-copy types, [`Deep`] for deep-copy types.
    type Copy: CopySelector;

    /// Whether every bit pattern of [`size_of::<Self>()`] bytes is a valid
    /// value of this type.
    ///
    /// This constant and [`is_valid_bits`] are meaningful only for zero-copy
    /// types. Checked deserialization validates with [`is_valid_bits`] the
    /// zero-copy values it reads or references in place, unless this constant
    /// is `true`; the constant is also used by the constant `NO_BIT_SCAN` of
    /// the trait `Checkable`. The default values are correct only for types
    /// accepting every bit pattern, such as the primitive numeric types: the
    /// standard types with invalid bit patterns and the [`Epserde`] derive
    /// macro override them, and implementations of the trait `Checkable` for
    /// zero-copy types rely on these items being correct. In particular, an
    /// implementation overriding [`is_valid_bits`] must set this constant to
    /// `false`, as otherwise checked deserialization never calls the method.
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`is_valid_bits`]: CopyType::is_valid_bits
    /// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
    const ANY_BITS: bool = true;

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
    /// Padding bytes are not inspected. See [`ANY_BITS`].
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`chunks_exact(size_of::<Self>())`]: slice::chunks_exact
    /// [`ANY_BITS`]: CopyType::ANY_BITS
    #[inline(always)]
    fn is_valid_bits(bytes: &[u8]) -> bool {
        let _ = bytes;
        true
    }

    /// Whether the memory representation of the values of this type contains no
    /// padding bytes, also inside their fields.
    ///
    /// Padding bytes are uninitialized, so they cannot be written by
    /// serialization: if this constant is `true`, values are serialized by
    /// writing directly their memory representation; if it is `false`, they are
    /// first copied to a buffer, where padding bytes are replaced with zeros by
    /// [`clear_padding`].
    ///
    /// The default value is correct only for types without padding: the
    /// [`Epserde`] derive macro overrides this constant and [`clear_padding`],
    /// and manual implementations for zero-copy types with padding must do the
    /// same.
    ///
    /// This constant is meaningful only for zero-copy types, and concerns only
    /// the bytes of the type itself: the constant with the same name of
    /// [`Checkable`] is meaningful for all types, and concerns also the
    /// zero-copy values that a deep-copy type contains (e.g., the elements of a
    /// vector). For zero-copy types, the two constants have the same value.
    ///
    /// [`clear_padding`]: CopyType::clear_padding
    /// [`Checkable`]: https://docs.rs/epserde/latest/epserde/checked/trait.Checkable.html
    /// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
    const NO_PADDING: bool = true;

    /// The number of padding kinds of this type, or zero if it is unknown.
    ///
    /// Two values have the same padding kind only if their padding bytes are at
    /// the same positions: for example, all values of a structure without enums
    /// have the same kind, and the kind of an enum depends on the variant. Kinds
    /// are used to clear padding faster.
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
    /// as [`clear_padding`]. It is called only if [`NO_PADDING`] is `false` and
    /// `__PADDING_KINDS` is not zero.
    ///
    /// [`clear_padding`]: CopyType::clear_padding
    /// [`NO_PADDING`]: CopyType::NO_PADDING
    #[doc(hidden)]
    fn __clear_padding_of_kind(kind: usize, bytes: &mut [MaybeUninit<u8>]) {
        let _ = (kind, bytes);
        unreachable!("the number of padding kinds is unknown");
    }

    /// Replaces with zeros the padding bytes in a copy of the memory
    /// representation of this value.
    ///
    /// The method must write a zero at the position of each padding byte of
    /// this value, including the padding bytes of its fields, and leave the
    /// other bytes unchanged. It is called only if [`NO_PADDING`] is `false`,
    /// and in that case it must be implemented.
    ///
    /// # Panics
    ///
    /// The method might panic if `bytes` is shorter than
    /// [`size_of::<Self>()`]. The default implementation panics if
    /// [`NO_PADDING`] is `false`.
    ///
    /// [`size_of::<Self>()`]: core::mem::size_of
    /// [`NO_PADDING`]: CopyType::NO_PADDING
    fn clear_padding(&self, bytes: &mut [MaybeUninit<u8>]) {
        let _ = bytes;
        assert!(
            Self::NO_PADDING,
            "CopyType::clear_padding is not implemented for type {}, which has padding",
            core::any::type_name::<Self>()
        );
    }
}

/// Marker trait for zero-copy types. You cannot implement this trait directly:
/// you rather implement the traits on which it depends, and then it is
/// automatically implemented by a blanket implementation.
///
/// Note that we require `SerInner<SerType = Self>` but just `DeserEpsInner` and
/// not, say, `HasDeserType<DeserType<'_> = &Self>`, which would be natural for
/// user-defined zero-copy types, because primitive types and standard zero-copy
/// zero-sized types such as `()` and `PhantomData` have deserialization type
/// `Self`.
pub trait ZeroCopy:
    CopyType<Copy = Zero>
    + Copy
    + DeserFullInner
    + DeserEpsInner
    + SerInner<SerType = Self>
    + TypeHash
    + AlignHash
    + PadTo
    + 'static
{
}

impl<
    T: CopyType<Copy = Zero>
        + Copy
        + SerInner<SerType = Self>
        + DeserFullInner
        + DeserEpsInner
        + TypeHash
        + AlignHash
        + PadTo
        + 'static,
> ZeroCopy for T
{
}

/// Marker trait for deep-copy types. You cannot implement this trait directly:
/// you rather implement the traits on which it depends, and then it is
/// automatically implemented by a blanket implementation.
///
/// Note that we require `SerInner` but no deserialization trait to make the
/// serialization of undeserializable types possible (for example, types
/// containing a `SerIter` field).
pub trait DeepCopy: CopyType<Copy = Deep> + SerInner<SerType: TypeHash + AlignHash> {}

impl<T: CopyType<Copy = Deep> + SerInner<SerType: TypeHash + AlignHash>> DeepCopy for T {}
