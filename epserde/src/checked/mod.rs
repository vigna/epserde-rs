/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Safe serialization and deserialization.
//!
//! The _checked_ methods of [`Serialize`] and [`Deserialize`] (whose names end
//! with `_checked`) are safe: arbitrary input bytes cannot cause undefined
//! behavior, but at most an error or a value different from the one that was
//! serialized. They are available for types implementing the marker trait
//! [`Checked`], which certifies that
//!
//! - every zero-copy type involved accepts every bit pattern (see
//!   [`CheckedZeroCopy`]), so ε-copy deserialization can safely reference
//!   the input bytes;
//!
//! - values whose type has a validity invariant, such as [`bool`], [`char`],
//!   or the nonzero integer types, are deserialized by value and checked in
//!   constant time;
//!
//! - strings are checked to be valid UTF-8, in time linear in their length;
//!
//! - every zero-copy type involved has no padding, so serialization writes
//!   only initialized bytes; this property is checked at compile time, and
//!   only by the checked serialization methods (see [below]).
//!
//! In particular, vectors, boxed slices, and arrays of [`bool`] or [`char`]
//! are not [`Checked`], as they are ε-copy deserialized as references to the
//! input bytes, which would require a linear-time check.
//!
//! The header of the serialized data is checked as usual, so type mismatches
//! are detected as errors; however, the soundness of checked deserialization
//! does not depend on the header, but only on the guarantees above.
//!
//! Memory mapping a file ([`Deserialize::mmap_checked`]) is still unsafe, as
//! the file might be modified while it is mapped; its only safety requirement
//! is that this does not happen. The other methods loading from a file copy
//! it into private memory, and are safe.
//!
//! The other (unchecked) methods of [`Serialize`] and [`Deserialize`] are
//! available for all types, but they are unsafe, as they perform no
//! validation. The two families of methods use the same format, so data
//! serialized by either can be deserialized by the other.
//!
//! For the standard types and for types deriving [`Epserde`], the
//! deserialization type of a [`Checked`] type is [`Checked`], too, as the
//! references, slices, and string slices introduced by ε-copy deserialization
//! are [`Checked`] whenever the types they replace are. Thus, a value ε-copy
//! deserialized from the output of a checked serialization can be serialized
//! again with the checked methods, yielding the same bytes.
//!
//! # Structures with padding
//!
//! Padding bytes accept every value, so a zero-copy structure with padding
//! (e.g., a `repr(C)` structure with a [`u8`] field followed by a [`u32`]
//! field) can be deserialized safely: if the types of its fields implement
//! [`CheckedZeroCopy`], it implements [`Checked`], and the checked
//! deserialization methods can be used. However, serializing the structure
//! writes its padding bytes, which are uninitialized: besides being undefined
//! behavior, this can in principle leak into the serialized data the previous
//! content of the memory holding the structure (e.g., a password or a key).
//! Thus, the structure can be serialized only with the unchecked methods:
//! using it (or a type containing it) with a checked serialization method is
//! a compile-time error. Such types can be serialized only with unsafe code,
//! but they can be loaded safely: in particular, existing data serialized by
//! the unchecked methods can be loaded by the checked methods. To serialize
//! such a type safely, replace its padding with explicit fields.
//!
//! The absence of padding is checked on the concrete types used with a
//! checked serialization method, so the check works also for generic
//! structures, but a structure with padding is reported by `cargo build`, and
//! not by `cargo check`.
//!
//! ```rust
//! # #[cfg(all(feature = "derive", feature = "std"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use epserde::prelude::*;
//!
//! #[derive(Epserde, Debug, PartialEq, Clone, Copy)]
//! #[repr(C)]
//! #[epserde(zero_copy)]
//! struct Padded {
//!     a: u8,
//!     b: u32,
//! }
//!
//! let v = vec![Padded { a: 0, b: 1 }];
//! let mut cursor = <AlignedCursor>::new();
//! // SAFETY: the padding bytes of the output are never accessed
//! unsafe { v.serialize(&mut cursor)? };
//! // No unsafe code, although the structure has padding
//! let eps = <Vec<Padded>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps, v.as_slice());
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "derive", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! # Derived types
//!
//! The [`Epserde`] derive macro implements [`Checked`] for every type whose
//! fields have types implementing [`Checked`]: no annotation is necessary.
//! For zero-copy structures, the types of the fields must implement
//! [`CheckedZeroCopy`], in which case the structure implements
//! [`CheckedZeroCopy`], too. The checked serialization methods check that
//! the size of a zero-copy structure is the sum of the sizes of its fields:
//! since zero-copy types are `repr(C)`, this happens if and only if the
//! structure has no padding. Zero-copy enums are never [`Checked`], as their
//! tags have invalid bit patterns and are not validated: deep-copy enums are
//! [`Checked`] when the types of their fields are, as their tags are
//! validated.
//!
//! The attribute `#[epserde(checked)]` asserts that a type is [`Checked`]
//! and can be used with all checked methods: if the type of a field does not
//! implement [`Checked`] (or [`CheckedZeroCopy`], for zero-copy structures),
//! the compiler reports an error at the definition of the type, pointing at
//! the field. The absence of padding is checked at the definition, too, for
//! the types of the fields not involving type or const parameters, and for
//! the type itself, if it has no parameters. The attribute is also a way for
//! library authors to promise that a type will remain usable with all checked
//! methods. The macro [`assert_checked!`] makes the same assertion on given
//! types, such as specific instantiations of a generic type.
//!
//! # Why is my type not checked?
//!
//! If a checked method is not available for your type, the compiler error
//! will name the type that is not [`Checked`] (or [`CheckedZeroCopy`]). The
//! possible reasons are:
//!
//! - a vector, boxed slice, array, tuple, or zero-copy structure contains
//!   [`bool`], [`char`], or nonzero integers, which have invalid bit patterns
//!   (store them as integers, or in a deep-copy structure, where they are
//!   deserialized by value and checked);
//!
//! - the type contains a zero-copy enum (make it deep-copy with
//!   `#[epserde(deep_copy)]`);
//!
//! - a type has hand-written (de)serialization code, or comes from a crate
//!   that does not derive [`Epserde`], and does not implement [`Checked`]
//!   (its author can implement it, if the code satisfies its requirements);
//!
//! - the feature `checked` of ε-serde is not enabled.
//!
//! If instead a checked serialization method fails to compile because the
//! evaluation of [`Checked::NO_PADDING`] panics, the error names a zero-copy
//! structure with padding (see [above]).
//!
//! The compiler might not show the full chain of types leading to the
//! offending one: in that case, mark your type with `#[epserde(checked)]`,
//! and the compiler will point at the offending field; if the type of the
//! field is one of yours, repeat the process on that type. Alternatively,
//! use [`assert_checked!`] on the types you are interested in.
//!
//! # Examples
//!
//! ```rust
//! # #[cfg(all(feature = "derive", feature = "std"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use epserde::prelude::*;
//!
//! #[derive(Epserde, Debug, PartialEq, Clone, Copy)]
//! #[repr(C)]
//! #[epserde(zero_copy)]
//! struct Point {
//!     x: u32,
//!     y: u32,
//! }
//!
//! #[derive(Epserde, Debug, PartialEq)]
//! struct Shape<P> {
//!     points: P,
//!     name: String,
//!     closed: bool,
//! }
//!
//! let shape = Shape {
//!     points: vec![Point { x: 0, y: 0 }, Point { x: 1, y: 2 }],
//!     name: "segment".to_string(),
//!     closed: false,
//! };
//!
//! let mut cursor = <AlignedCursor>::new();
//! shape.serialize_checked(&mut cursor)?;
//!
//! // No unsafe code: points is ε-copy deserialized as a &[Point]
//! let eps = <Shape<Vec<Point>>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps.points, shape.points.as_slice());
//! assert_eq!(eps.name, "segment");
//!
//! // Corrupting the bool field yields an error
//! let mut bytes = cursor.as_bytes().to_vec();
//! *bytes.last_mut().unwrap() = 2;
//! let mut reader = std::io::Cursor::new(&bytes);
//! assert!(<Shape<Vec<Point>>>::deserialize_full_checked(&mut reader).is_err());
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "derive", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! [`Serialize`]: crate::ser::Serialize
//! [`Deserialize`]: crate::deser::Deserialize
//! [`Deserialize::mmap_checked`]: crate::deser::Deserialize::mmap_checked
//! [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
//! [`assert_checked!`]: crate::assert_checked
//! [below]: #structures-with-padding
//! [above]: #structures-with-padding

mod impls;

use crate::traits::{CopySelector, Deep, Zero};

/// Marker trait for types supporting the safe (checked) methods of
/// [`Serialize`] and [`Deserialize`].
///
/// See the [module documentation] for the guarantees this trait provides.
/// The [`Epserde`] derive macro implements this trait automatically whenever
/// possible.
///
/// Types with hand-written (de)serialization code can implement this trait
/// if their code satisfies the requirements below. The constant [`NO_PADDING`]
/// must evaluate the constants of the types the serialization code relies
/// upon (usually, the types of the fields), e.g.,
/// `<&[u8] as Checked>::NO_PADDING`: as constants of types without
/// parameters are evaluated at the definition, if one of these types has
/// padding the compiler reports an error at the definition of the
/// implementation. A type that cannot be deserialized in some way (e.g.,
/// full-copy) must return an error (e.g., [`FullCopyUnsupported`]). If the
/// type implements [`DeserInner`], its deserialization type should implement
/// this trait, too, so that ε-copy deserialized values can be serialized again
/// with the checked methods. See the [advanced example] in the README.
///
/// # Safety
///
/// Implementing this trait certifies that:
///
/// - deserializing the type (full-copy or ε-copy) from a backend in checked
///   mode (see [`ReadWithPos::is_checked`]) is sound for every input, that
///   is, it either returns a valid value or an error;
///
/// - if the evaluation of [`NO_PADDING`] succeeds, serializing a value of the
///   type writes only initialized bytes (in particular, the zero-copy values
///   it contains have no padding).
///
/// The first guarantee must not depend on [`NO_PADDING`]. For the second
/// guarantee, [`NO_PADDING`] must evaluate the constants of all
/// implementations the serialization code relies upon, and code serializing
/// values relying on this trait must evaluate [`NO_PADDING`], as the checked
/// serialization methods do.
///
/// [module documentation]: crate::checked
/// [`Serialize`]: crate::ser::Serialize
/// [`Deserialize`]: crate::deser::Deserialize
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`ReadWithPos::is_checked`]: crate::deser::ReadWithPos::is_checked
/// [`NO_PADDING`]: Checked::NO_PADDING
/// [`FullCopyUnsupported`]: crate::deser::Error::FullCopyUnsupported
/// [`DeserInner`]: crate::deser::DeserInner
/// [advanced example]: https://github.com/vigna/epserde-rs#example-advanced-structures-containing-references
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not support checked (de)serialization",
    label = "`{Self}` is not `Checked`",
    note = "types deriving `Epserde` are `Checked` when the types of all their fields are, except for zero-copy enums; types with hand-written (de)serialization code are `Checked` only if they implement it",
    note = "to find which field is not `Checked`, mark a type containing it with `#[epserde(checked)]`, or use `epserde::assert_checked!` on it",
    note = "see https://docs.rs/epserde/latest/epserde/checked/ for more information"
)]
pub unsafe trait Checked {
    /// A constant whose evaluation asserts at compile time that the zero-copy
    /// types involved have no padding, certifying the serialization guarantee
    /// of this trait.
    ///
    /// The evaluation chains the constants of the types involved (e.g., of
    /// the types of the fields), and fails, naming the structure, if one of
    /// them has padding. The deserialization guarantee does not depend on it.
    const NO_PADDING: ();
}

/// Marker trait for zero-copy types that can be referenced in place by
/// checked methods.
///
/// This trait is a subtrait of [`Checked`]: [`bool`], [`char`], and nonzero
/// integers are [`Checked`], as they are checked when deserialized by value,
/// but they are not [`CheckedZeroCopy`], as they have invalid bit patterns.
///
/// The [`Epserde`] derive macro implements this trait automatically for
/// zero-copy structures whose fields have types implementing this trait.
/// Zero-copy types with hand-written (de)serialization code can implement it
/// if they satisfy the requirements below.
///
/// # Safety
///
/// The type must be zero-copy, and every bit pattern of
/// [`size_of::<Self>()`] bytes must be a valid value of the type. Moreover, if
/// the evaluation of [`Checked::NO_PADDING`] succeeds, the type must have no
/// padding bytes.
///
/// [`size_of::<Self>()`]: core::mem::size_of
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be referenced in place by checked methods",
    label = "`{Self}` is not `CheckedZeroCopy`",
    note = "vectors, boxed slices, arrays, tuples, and zero-copy structures are referenced in place, so their elements and fields must accept every bit pattern: `bool`, `char`, and nonzero integers do not",
    note = "to find which field is not `CheckedZeroCopy`, mark a type containing it with `#[epserde(checked)]`, or use `epserde::assert_checked!` on it",
    note = "see https://docs.rs/epserde/latest/epserde/checked/ for more information"
)]
pub unsafe trait CheckedZeroCopy: Checked {}

/// Selects the requirement for the elements of a sequence (vector, boxed
/// slice, slice, or array) to be [`Checked`] depending on their
/// [`CopySelector`].
///
/// Zero-copy elements are ε-copy deserialized as references to the input
/// bytes, so they must implement [`CheckedZeroCopy`]; deep-copy elements must
/// implement [`Checked`]. Thus, for example, `Vec<bool>` is not [`Checked`],
/// whereas `Vec<Option<bool>>` is.
///
/// This trait is sealed: it is implemented for [`Zero`] by the types
/// implementing [`CheckedZeroCopy`], and for [`Deep`] by the types
/// implementing [`Checked`].
pub trait CheckedElem<C: CopySelector>: Checked + private::Sealed<C> {}

impl<T: CheckedZeroCopy> CheckedElem<Zero> for T {}

impl<T: Checked> CheckedElem<Deep> for T {}

mod private {
    use super::{Checked, CheckedZeroCopy};
    use crate::traits::{CopySelector, Deep, Zero};

    /// Prevents implementations of [`CheckedElem`] outside this crate.
    ///
    /// [`CheckedElem`]: super::CheckedElem
    pub trait Sealed<C: CopySelector> {}

    impl<T: CheckedZeroCopy> Sealed<Zero> for T {}

    impl<T: Checked> Sealed<Deep> for T {}
}

/// Evaluates [`Checked::NO_PADDING`] for the given type.
///
/// The code generated by the [`Epserde`] derive macro chains the constants
/// of the fields through this function. A call is evaluated only when the
/// calling constant is, so a field type with padding is reported only when
/// the containing type is used with a checked serialization method.
///
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
#[doc(hidden)]
pub const fn __verify<T: Checked + ?Sized>() {
    T::NO_PADDING
}

/// Asserts at compile time that the given types are [`Checked`] and can be
/// used with all checked methods.
///
/// The assertion is checked by `cargo check`, too, and includes the absence
/// of padding in zero-copy structures, which is necessary for serialization,
/// so it is useful to check specific instantiations of generic types. If a type is not [`Checked`], the
/// compiler reports which of the types it contains is the culprit.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "derive")]
/// # {
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Counters<const N: usize> {
///     absolute: u32,
///     relative: [u32; N],
/// }
///
/// epserde::assert_checked!(Counters<4>, Vec<Counters<8>>, Option<String>);
/// # }
/// ```
#[macro_export]
macro_rules! assert_checked {
    ($($ty:ty),+ $(,)?) => {
        $(
            const _: () = <$ty as $crate::checked::Checked>::NO_PADDING;
        )+
    };
}

/// Compile-time checks.
///
/// Some checks are performed at compile time, after monomorphization, so
/// they are tested by the `compile_fail` doctests below, which run a full
/// compilation (trybuild runs `cargo check`). Since stable
/// rustdoc does not check error codes, every `compile_fail` doctest is paired
/// with a compiling twin that differs only in the property being tested.
///
/// A non-generic structure with padding marked with `#[epserde(checked)]` is
/// rejected at the definition:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct NoPadding { a: u32, b: u32 }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Padding { a: u8, b: u32 }
/// ```
///
/// Trailing padding introduced by alignment is rejected, too:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, align(4))]
/// #[epserde(zero_copy, checked)]
/// struct Aligned { a: u32 }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, align(8))]
/// #[epserde(zero_copy, checked)]
/// struct OverAligned { a: u32 }
/// ```
///
/// An instantiation with padding of a generic structure is rejected when it
/// is serialized, also through a deep-copy structure and a vector:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Holder<P> { p: P }
///
/// let h = Holder { p: vec![Pair { a: 1_u32, b: 2_u32 }] };
/// let _ = h.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Holder<P> { p: P }
///
/// let h = Holder { p: vec![Pair { a: 1_u8, b: 2_u32 }] };
/// let _ = h.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// The same happens in a boxed slice:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// let b: Box<[Pair<u32, u32>]> = Box::new([]);
/// let _ = b.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// let b: Box<[Pair<u8, u32>]> = Box::new([]);
/// let _ = b.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// Or in an array inside an option:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// let o: Option<[Pair<u16, u16>; 2]> = None;
/// let _ = o.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// let o: Option<[Pair<u8, u16>; 2]> = None;
/// let _ = o.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// Zero-copy enums cannot be checked, as their tags have invalid bit
/// patterns:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(deep_copy, checked)]
/// enum Tag { A, B }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, checked)]
/// enum Tag { A, B }
/// ```
///
/// Without the attribute, a structure with padding compiles, but it cannot be
/// used with checked serialization methods:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// let _ = unsafe { [Padding { a: 0, b: 0 }].serialize(&mut <AlignedCursor>::new()) };
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// let _ = [Padding { a: 0, b: 0 }].serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// A structure with padding can be a field of other types, which can be used
/// with the unchecked methods, but not with the checked serialization
/// methods:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// #[derive(Epserde)]
/// struct Holder { v: Vec<Padding> }
///
/// let _ = unsafe { Holder { v: vec![] }.serialize(&mut <AlignedCursor>::new()) };
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// #[derive(Epserde)]
/// struct Holder { v: Vec<Padding> }
///
/// let _ = Holder { v: vec![] }.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// A generic type marked with `#[epserde(checked)]` with a field type not
/// involving parameters with padding is rejected at the definition:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct NoPadding { a: u32, b: u32 }
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Holder<T> { v: Vec<NoPadding>, t: T }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Holder<T> { v: Vec<Padding>, t: T }
/// ```
///
/// A type marked with `#[epserde(checked)]` whose fields are not checked is
/// rejected at the definition:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Flags<T> { flags: Vec<u8>, t: T }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(checked)]
/// struct Flags<T> { flags: Vec<bool>, t: T }
/// ```
///
/// Without the attribute, the type compiles, but it cannot be used with
/// checked methods:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Flags { flags: Vec<bool> }
///
/// let _ = unsafe { Flags { flags: vec![] }.serialize(&mut <AlignedCursor>::new()) };
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Flags { flags: Vec<bool> }
///
/// let _ = Flags { flags: vec![] }.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// [`assert_checked!`] rejects an instantiation that is not checked:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// epserde::assert_checked!(Pair<u32, u32>, Vec<Pair<u16, u16>>);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// epserde::assert_checked!(Pair<u32, u32>, Vec<Pair<u8, u16>>);
/// ```
///
/// [`assert_checked!`]: crate::assert_checked
#[cfg(all(doctest, feature = "derive", feature = "std"))]
pub struct CompileChecks;
