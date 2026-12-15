/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Safe serialization and deserialization.
//!
//! The _checked_ methods of [`Serialize`] and [`Deserialize`] (whose names end
//! with `_checked`) are safe: arbitrary input bytes cannot cause undefined
//! behavior, but at most an error, a panic, or a value different from the one
//! that was serialized. They are available for types implementing the unsafe
//! trait [`Checkable`], which the standard types implement, and which the
//! types deriving [`Epserde`] implement whenever the types of their fields
//! do.
//!
//! In checked mode, deserialization validates the data it reads:
//!
//! - zero-copy values whose type has invalid bit patterns, such as [`bool`],
//!   [`char`], the nonzero integer types, zero-copy enums, and zero-copy
//!   structures, arrays, and tuples containing them, are validated both when
//!   they are deserialized by value and when ε-copy deserialization references
//!   them in place (e.g., as the elements of a vector);
//!
//! - strings are checked to be valid UTF-8.
//!
//! Zero-copy types accepting every bit pattern, such as the primitive numeric
//! types and zero-copy structures containing only such types, are not
//! inspected: ε-copy deserialization of a vector of such types takes constant
//! time, as usual. Validating a single value takes time bounded by the size of
//! its type, but validating the elements of a vector, boxed slice, or slice
//! whose zero-copy element type has invalid bit patterns, or the bytes of a
//! string, takes time linear in their length (see [below]); in particular, when
//! deserializing from a memory-mapped file, the pages containing the bytes to
//! validate (e.g., the [`bool`] fields of the elements of a vector of zero-copy
//! structures) are read.
//!
//! The checked serialization methods assert at compile time that the zero-copy
//! types involved have no padding, so that serialization writes only
//! initialized bytes. Deserialization does not need this property: types with
//! padding can be deserialized with the checked methods (see [below][padding]).
//!
//! The header of the serialized data is checked as usual, so type mismatches
//! are detected as errors; however, the soundness of checked deserialization
//! does not depend on the header.
//!
//! Memory mapping a file ([`Deserialize::mmap_checked`]) is still unsafe, as
//! the file might be modified while it is mapped; its only safety requirement
//! is that this does not happen. The other methods loading from a file copy
//! it into private memory, and are safe.
//!
//! The _unchecked_ methods of [`Serialize`] and [`Deserialize`] (whose names
//! end with `_unchecked`) are available for all types, but they are unsafe, as
//! they perform no validation. The two families of methods use the same
//! format, so data serialized by either can be deserialized by the other.
//!
//! For the standard types and for types deriving [`Epserde`], the
//! deserialization type of a [`Checkable`] type is [`Checkable`], too, as the
//! references, slices, and string slices introduced by ε-copy deserialization
//! are [`Checkable`] whenever the types they replace are. Thus, a value ε-copy
//! deserialized from the output of a checked serialization can be serialized
//! again with the checked methods, yielding the same bytes (except for types
//! containing the deprecated [`PhantomDeserData`], as replacing its type
//! parameter changes the serialization type).
//!
//! # Linear-time validation
//!
//! Checked deserialization validates in time linear in the length of the data
//! the elements of the vectors, boxed slices, and slices whose zero-copy
//! element type has invalid bit patterns (e.g., `Vec<bool>`, `Vec<char>`, or a
//! vector of zero-copy structures with a [`bool`] field), and strings. Single
//! values of zero-copy types are validated in time bounded by the size of their
//! type. These bounds hold for the standard types and for the types deriving
//! [`Epserde`]: if a zero-copy type has a hand-written implementation of
//! [`CopyType::is_valid_bits`], validating its values, and those of the types
//! containing it, takes the time required by the implementation.
//!
//! The constants [`Checkable::NO_BIT_SCAN`] and [`Checkable::NO_UTF8_SCAN`]
//! state whether checked deserialization of a type performs no such
//! validation, and the attributes `#[epserde(no_bit_scan)]` and
//! `#[epserde(no_utf8_scan)]` assert it (see [assertions]), so that a
//! modification of the type, or of the types it contains, cannot introduce
//! linear-time validation by mistake:
//!
//! ```rust
//! # #[cfg(feature = "derive")]
//! # {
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
//! // A tag string is fine, but data must be accessed in place
//! #[derive(Epserde)]
//! #[epserde(no_bit_scan)]
//! struct Shape {
//!     points: Vec<Point>,
//!     name: String,
//!     closed: bool,
//! }
//!
//! epserde::assert_no_bit_scan!(Vec<Point>, [bool; 4]);
//! epserde::assert_no_utf8_scan!(Vec<Point>);
//! # }
//! ```
//!
//! # Memory usage
//!
//! Checked deserialization uses memory proportional to the length of the
//! input, with a constant depending on the types involved, also when the input
//! contains corrupted lengths of vectors, boxed slices, or strings: a vector
//! is allocated at once only if it is small, or if it fits in the length of
//! the input, when the length is available; otherwise, the memory of the
//! vector grows as its elements are read.
//!
//! The length of the input is available to ε-copy deserialization (and thus
//! to the methods returning a [`MemCase`]) and to
//! [`Deserialize::load_full_checked`] (as the length of the file). In these
//! cases, a vector of zero-copy values is allocated at once, and read with a
//! single operation, so its checked full-copy deserialization is about as fast
//! as the unchecked one, if its values are not validated. A vector of deep-copy
//! values is allocated at once if its size in memory is not greater than the
//! length of the input, but it might be greater, as the serialized form of a
//! deep-copy value can be shorter than the value (e.g., that of `None` is a
//! single byte): in this case, the vector grows as its elements are read.
//!
//! [`Deserialize::deserialize_full_checked`] reads from a generic reader, whose
//! length is not available, so it reads vectors of zero-copy values in chunks,
//! which is slower: to deserialize the content of a file, use
//! [`Deserialize::load_full_checked`].
//!
//! # Structures with padding
//!
//! Padding bytes accept every value, so a zero-copy structure with padding
//! (e.g., a `repr(C)` structure with a [`u8`] field followed by a [`u32`]
//! field) can be deserialized safely. However, serializing the structure
//! writes its padding bytes, which are uninitialized: accessing them in the
//! serialized data is undefined behavior, and they can in principle leak the
//! previous content of the memory holding the structure (e.g., a password or
//! a key). Thus, the structure can be serialized only with the unchecked
//! methods: using it (or a type containing it) with a checked serialization
//! method is a compile-time error. Such types can be serialized only with
//! unsafe code, but they can be loaded safely: in particular, existing data
//! serialized by the unchecked methods can be loaded by the checked methods.
//! To serialize such a type safely, replace its padding with explicit fields.
//! Note that this changes the [type hash], even if the memory layout is the
//! same, so data serialized with the original definition cannot be deserialized
//! with the new one: to convert existing data, deserialize it with the original
//! definition (the checked methods can be used), copy the values into the new
//! structure, and serialize the result.
//!
//! For a zero-copy enum with fields, the bytes following the fields of a
//! variant that is shorter than the enum are padding, too: such an enum can be
//! serialized by the checked methods only if all its variants fill the enum.
//!
//! The absence of padding is checked on the concrete types used with a
//! checked serialization method, so the check works also for generic
//! structures, but a structure with padding is reported by `cargo build`, and
//! not by `cargo check`. The attribute `#[epserde(no_padding)]` asserts it at
//! the definition of a type (see [assertions]).
//!
//! ```rust
//! # #[cfg(all(feature = "derive", feature = "std"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use epserde::prelude::*;
//!
//! // #[epserde(no_padding)] would make this definition a compile-time error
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
//! unsafe { v.serialize_unchecked(&mut cursor)? };
//! // No unsafe code, although the structure has padding
//! let eps = <Vec<Padded>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps, v.as_slice());
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "derive", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! # Assertions
//!
//! Four attributes of the [`Epserde`] derive macro, and four corresponding
//! macros, assert properties of types at compile time. All of them assert
//! that the types involved can be used with the checked methods, that is, that
//! they implement [`Checkable`] and satisfy the assertions of their own
//! attributes (see [`Checkable::ASSERTIONS`]): for example, a field of type
//! `Holder<bool>`, where `Holder` has the attribute `#[epserde(no_bit_scan)]`,
//! is reported. `#[epserde(checkable)]` and [`assert_checkable!`] assert just
//! this property; the others assert a further property:
//!
//! - `#[epserde(no_padding)]` and [`assert_no_padding!`] assert that the type
//!   has no padding, so that it can be used with the checked serialization
//!   methods;
//!
//! - `#[epserde(no_bit_scan)]` and [`assert_no_bit_scan!`] assert that checked
//!   deserialization of the type does not validate the elements of vectors,
//!   boxed slices, or slices of zero-copy values, that is, that the zero-copy
//!   element types of the sequences involved accept every bit pattern (see
//!   [`Checkable::NO_BIT_SCAN`]); on a zero-copy type, which contains no
//!   sequences, the attribute asserts instead that the type accepts every bit
//!   pattern, so that the elements of a sequence of the type are not validated
//!   (the corresponding macro assertion is `assert_no_bit_scan!(Vec<T>)`), and
//!   it cannot be used on zero-copy enums, whose tags have invalid bit
//!   patterns;
//!
//! - `#[epserde(no_utf8_scan)]` and [`assert_no_utf8_scan!`] assert that
//!   checked deserialization of the type does not validate strings (see
//!   [`Checkable::NO_UTF8_SCAN`]); the attribute cannot be used on zero-copy
//!   types, which contain no strings.
//!
//! The attributes are checked at the definition of the type, also by `cargo
//! check`, on the types of the fields not involving type or const parameters,
//! and, for `#[epserde(no_padding)]` on a zero-copy type without type or const
//! parameters, on the layout of the type itself: if an assertion does not
//! hold, the compiler reports an error pointing at the field (or at the type).
//! The macros are checked by `cargo check`, too, so they are useful to check
//! specific instantiations of generic types.
//!
//! For a type with type or const parameters, the assertions of its attributes
//! are checked also on the instantiations used with a checked method, as part
//! of the evaluation of [`Checkable::ASSERTIONS`], also when the type is
//! contained in another type: since this happens after monomorphization, the
//! error is reported by `cargo build`, and not by `cargo check` (an
//! instantiation that is not [`Checkable`] cannot be used with the checked
//! methods at all, so `#[epserde(checkable)]` needs no such check). In
//! particular, `#[epserde(no_padding)]` on a generic type is checked also by
//! the checked deserialization methods; the error names the attribute for the
//! layout of a zero-copy type, and the type with padding for the types of the
//! fields.
//!
//! # Hand-written code
//!
//! The [`Epserde`] derive macro implements [`Checkable`] for every type whose
//! fields have types implementing [`Checkable`]: no annotation is necessary. A
//! type with hand-written (de)serialization code, or coming from a crate that
//! does not derive [`Epserde`], is [`Checkable`] only if it implements the
//! trait, which its author can do if the code satisfies its requirements. The
//! constants of the trait are usually defined with the macro
//! [`checkable_constants!`], given the types the code relies upon. A type
//! containing a type that is not [`Checkable`] is not [`Checkable`] either: the
//! compiler error of a checked method names the type that is not [`Checkable`].
//! To find the culprit, add `#[epserde(checkable)]` to a type deriving
//! [`Epserde`], so that the compiler reports an error pointing at the field
//! whose type is not [`Checkable`]; the attribute also makes sure that a
//! modification of the type, or of the types it contains, does not make the
//! checked methods unavailable by mistake. Checked methods are also unavailable
//! if the feature `checked` of ε-serde is not enabled.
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
//!     flags: Vec<bool>,
//! }
//!
//! let shape = Shape {
//!     points: vec![Point { x: 0, y: 0 }, Point { x: 1, y: 2 }],
//!     name: "segment".to_string(),
//!     flags: vec![true, false],
//! };
//!
//! let mut cursor = <AlignedCursor>::new();
//! shape.serialize_checked(&mut cursor)?;
//!
//! // No unsafe code: points is ε-copy deserialized as a &[Point], and
//! // flags as a &[bool], whose elements are validated
//! let eps = <Shape<Vec<Point>>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps.points, shape.points.as_slice());
//! assert_eq!(eps.name, "segment");
//! assert_eq!(eps.flags, &[true, false]);
//!
//! // Corrupting a boolean yields an error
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
//! [`Deserialize::mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.mmap_checked
//! [`Deserialize::load_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_full_checked
//! [`Deserialize::deserialize_full_checked`]: crate::deser::Deserialize::deserialize_full_checked
//! [`MemCase`]: crate::deser::MemCase
//! [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
//! [`PhantomDeserData`]: crate::PhantomDeserData
//! [`CopyType::is_valid_bits`]: crate::traits::CopyType::is_valid_bits
//! [`assert_no_padding!`]: crate::assert_no_padding
//! [`assert_checkable!`]: crate::assert_checkable
//! [`checkable_constants!`]: crate::checkable_constants
//! [`assert_no_bit_scan!`]: crate::assert_no_bit_scan
//! [`assert_no_utf8_scan!`]: crate::assert_no_utf8_scan
//! [below]: #linear-time-validation
//! [assertions]: #assertions
//! [padding]: #structures-with-padding
//! [type hash]: crate::traits::TypeHash

mod impls;

/// Unsafe trait for types supporting the safe (checked) methods of
/// [`Serialize`] and [`Deserialize`].
///
/// See the [module documentation] for the guarantees this trait provides.
/// The [`Epserde`] derive macro implements this trait automatically whenever
/// the types of the fields implement it.
///
/// Types with hand-written (de)serialization code can implement this trait
/// if their code satisfies the requirements of the [Safety] section. The
/// following requirements do not affect safety, but make the implementation
/// behave as derived implementations do:
///
/// - The constants should be defined by the macro [`checkable_constants!`],
///   given the types the code relies upon, so that a type with padding is
///   reported only when the implementing type is used with a checked
///   serialization method (and not at the definition of every type containing
///   it), [`NO_BIT_SCAN`] and [`NO_UTF8_SCAN`] are the conjunctions of the
///   constants of those types (and `false` if the code itself performs the
///   corresponding validation in linear time, which the macro must be told),
///   and the assertions of the attributes of the [`Epserde`] derive macro on
///   the instantiations of generic types are evaluated, too.
///
/// - A type that cannot be deserialized in some way (e.g., full-copy) can
///   panic, but it should rather return an error (e.g., [`FullCopyUnsupported`]).
///
/// - If the type implements [`DeserInner`], its deserialization type should
///   implement this trait, too, so that ε-copy deserialized values can be
///   serialized again with the checked methods.
///
/// See the [advanced example] in the crate documentation.
///
/// # Safety
///
/// Implementing this trait certifies that:
///
/// - deserializing the type (full-copy or ε-copy) from a backend in checked
///   mode (see [`ReadWithPos::is_checked`]) is sound for every input, that
///   is, it returns a valid value, returns an error, or panics;
///
/// - if the evaluation of [`NO_PADDING`] succeeds, serializing a value of the
///   type writes only initialized bytes (in particular, the zero-copy values
///   it contains have no padding).
///
/// The first guarantee must not depend on [`NO_PADDING`]. If the
/// deserialization code passes to other code a backend wrapping the one it
/// received, the wrapper must forward [`ReadWithPos::is_checked`]; if it
/// creates a backend (e.g., for part of its input), the backend must be in
/// checked mode whenever the one it received is (see
/// [`SliceWithPos::new_checked`] and [`ReaderWithPos::new_checked`]). For the
/// second guarantee, [`NO_PADDING`] must evaluate the constants of all the
/// types the serialization code relies upon, and code serializing values
/// relying on this trait must evaluate [`NO_PADDING`], as the checked
/// serialization methods do.
///
/// For a zero-copy type, the deserialization code of ε-serde validates values
/// read in checked mode using [`CopyType::is_valid_bits`], unless
/// [`CopyType::ANY_BITS`] is `true`: thus, for the first guarantee, the
/// two items must be correct for the type, and their default values are
/// correct only if every bit pattern is a valid value of the type.
///
/// The other constants do not affect safety.
///
/// [Safety]: #safety
/// [`checkable_constants!`]: crate::checkable_constants
/// [module documentation]: crate::checked
/// [`Serialize`]: crate::ser::Serialize
/// [`Deserialize`]: crate::deser::Deserialize
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`ReadWithPos::is_checked`]: crate::deser::ReadWithPos::is_checked
/// [`SliceWithPos::new_checked`]: crate::deser::SliceWithPos::new_checked
/// [`ReaderWithPos::new_checked`]: crate::deser::ReaderWithPos::new_checked
/// [`NO_PADDING`]: Checkable::NO_PADDING
/// [`NO_BIT_SCAN`]: Checkable::NO_BIT_SCAN
/// [`NO_UTF8_SCAN`]: Checkable::NO_UTF8_SCAN
/// [`ASSERTIONS`]: Checkable::ASSERTIONS
/// [`FullCopyUnsupported`]: crate::deser::Error::FullCopyUnsupported
/// [`DeserInner`]: crate::deser::DeserInner
/// [advanced example]: crate#example-advanced-structures-containing-references
/// [`CopyType::is_valid_bits`]: crate::traits::CopyType::is_valid_bits
/// [`CopyType::ANY_BITS`]: crate::traits::CopyType::ANY_BITS
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not support checked (de)serialization",
    label = "`{Self}` is not `Checkable`",
    note = "types deriving `Epserde` are `Checkable` when the types of all their fields are; types with hand-written (de)serialization code are `Checkable` only if they implement it (the macro `epserde::checkable_constants!` defines the constants of the implementation)",
    note = "to find which field is not `Checkable`, add `#[epserde(checkable)]` to the types deriving `Epserde` you are interested in",
    note = "see https://docs.rs/epserde/latest/epserde/checked/ for more information"
)]
pub unsafe trait Checkable {
    /// A constant whose evaluation asserts at compile time that the zero-copy
    /// types involved have no padding, certifying the serialization guarantee
    /// of this trait.
    ///
    /// The evaluation chains the constants of the types involved (e.g., of
    /// the types of the fields), and fails, naming the type, if one of them
    /// has padding. The deserialization guarantee does not depend on it.
    const NO_PADDING: ();

    /// Whether checked deserialization does not validate the elements of
    /// sequences (vectors, boxed slices, or slices) of zero-copy values, that
    /// is, whether the zero-copy element types of the sequences involved accept
    /// every bit pattern.
    ///
    /// The value is the conjunction of the constants of the types involved.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#linear-time-validation
    const NO_BIT_SCAN: bool;

    /// Whether checked deserialization does not validate strings, that is,
    /// whether it does not check that strings are valid UTF-8.
    ///
    /// The value is the conjunction of the constants of the types involved.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#linear-time-validation
    const NO_UTF8_SCAN: bool;

    /// A constant whose evaluation asserts at compile time the properties
    /// that the types involved require of their instantiations.
    ///
    /// All checked methods evaluate this constant. The [`Epserde`] derive
    /// macro uses it to assert the properties stated by the attributes
    /// `#[epserde(no_padding)]`, `#[epserde(no_bit_scan)]`, and
    /// `#[epserde(no_utf8_scan)]` on the instantiations of generic types (see
    /// the [module documentation]). The evaluation chains the constants of the
    /// types involved, so that the assertions of nested types are evaluated,
    /// too. The constant does not affect safety.
    ///
    /// [module documentation]: crate::checked#assertions
    /// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
    const ASSERTIONS: ();
}

/// Evaluates [`Checkable::NO_PADDING`] for the given type, when the calling
/// constant is evaluated. Used by [`checkable_constants!`] and by the code
/// generated by the Epserde derive macro.
///
/// Naming the constant of a type without parameters, as in `<Vec<Padded> as
/// Checkable>::NO_PADDING`, evaluates it at the definition of the calling
/// constant, so a type containing a type with padding would not compile at
/// all; a call to this function, instead, is evaluated only when the calling
/// constant is, so a type with padding is reported only when the type
/// containing it is used with a checked serialization method, with
/// [`assert_no_padding!`], or, if the type containing it is an instantiation of
/// a generic type with the attribute `#[epserde(no_padding)]`, with any checked
/// method.
///
/// [`assert_no_padding!`]: crate::assert_no_padding
/// [`checkable_constants!`]: crate::checkable_constants
#[doc(hidden)]
pub const fn __chain_no_padding<T: Checkable + ?Sized>() {
    T::NO_PADDING
}

/// Evaluates [`Checkable::ASSERTIONS`] for the given type, when the calling
/// constant is evaluated, as [`__chain_no_padding`] does for
/// [`Checkable::NO_PADDING`]. Used by [`checkable_constants!`] and by the code
/// generated by the Epserde derive macro.
///
/// [`checkable_constants!`]: crate::checkable_constants
#[doc(hidden)]
pub const fn __chain_assertions<T: Checkable + ?Sized>() {
    T::ASSERTIONS
}

/// Defines the constants of [`Checkable`] in a hand-written implementation,
/// chaining those of the given types.
///
/// The types must be the types the (de)serialization code of the implementing
/// type relies upon (usually, the types of the fields). The macro defines
/// [`NO_BIT_SCAN`] and [`NO_UTF8_SCAN`] as the conjunctions of the constants
/// of the types, and [`NO_PADDING`] and [`ASSERTIONS`] as constants evaluating
/// those of the types when they are evaluated, so that, for example, a type
/// with padding is reported only when the implementing type is used with a
/// checked serialization method. The constants thus satisfy the requirements
/// in the documentation of [`Checkable`]. With no types, the constants assert
/// nothing and are `true`.
///
/// If the code of the implementing type itself validates data in linear time,
/// add after a semicolon `no_bit_scan = false` (if it validates the elements of
/// sequences of zero-copy values whose type has invalid bit patterns), or
/// `no_utf8_scan = false` (if it validates strings), or both, in this order.
/// The given values, which can be any constant Boolean expression, are combined
/// by conjunction with the constants of the types.
///
/// # Examples
///
/// ```
/// use epserde::checked::Checkable;
///
/// struct Data<'a> {
///     bytes: &'a [u8],
///     name: String,
/// }
///
/// // SAFETY: deserialization of Data (not shown) is sound on every input
/// // in checked mode, and serialization relies on the given types
/// unsafe impl Checkable for Data<'_> {
///     epserde::checkable_constants!(&[u8], String);
/// }
///
/// assert!(<Data as Checkable>::NO_BIT_SCAN);
/// assert!(!<Data as Checkable>::NO_UTF8_SCAN);
/// ```
///
/// A type whose deserialization code checks itself that its bytes are valid
/// UTF-8:
///
/// ```
/// use epserde::checked::Checkable;
///
/// struct Name(Vec<u8>);
///
/// // SAFETY: deserialization of Name (not shown) is sound on every input in
/// // checked mode, as it checks that the bytes are valid UTF-8
/// unsafe impl Checkable for Name {
///     epserde::checkable_constants!(Vec<u8>; no_utf8_scan = false);
/// }
///
/// assert!(<Name as Checkable>::NO_BIT_SCAN);
/// assert!(!<Name as Checkable>::NO_UTF8_SCAN);
/// ```
///
/// [`NO_PADDING`]: Checkable::NO_PADDING
/// [`NO_BIT_SCAN`]: Checkable::NO_BIT_SCAN
/// [`NO_UTF8_SCAN`]: Checkable::NO_UTF8_SCAN
/// [`ASSERTIONS`]: Checkable::ASSERTIONS
#[macro_export]
macro_rules! checkable_constants {
    ($($ty:ty),* ; no_bit_scan = $no_bit_scan:expr $(, no_utf8_scan = $no_utf8_scan:expr)? $(,)?) => {
        $crate::__checkable_constants!(
            [$($ty),*] {} {} { $no_bit_scan } { true $(&& $no_utf8_scan)? }
        );
    };
    ($($ty:ty),* ; no_utf8_scan = $no_utf8_scan:expr $(,)?) => {
        $crate::__checkable_constants!([$($ty),*] {} {} { true } { $no_utf8_scan });
    };
    ($($ty:ty),* $(,)?) => {
        $crate::__checkable_constants!([$($ty),*] {} {});
    };
}

/// Defines the constants of [`Checkable`] chaining those of the given types,
/// as [`checkable_constants!`] does, appending the given statements to the
/// constants [`Checkable::NO_PADDING`] and [`Checkable::ASSERTIONS`], and
/// combining by conjunction the given optional expressions with the constants
/// [`Checkable::NO_BIT_SCAN`] and [`Checkable::NO_UTF8_SCAN`]. Used by
/// [`checkable_constants!`] and by the Epserde derive macro, which appends the
/// check of the layout of zero-copy types and the assertions of the attributes
/// on the instantiations of generic types.
#[doc(hidden)]
#[macro_export]
macro_rules! __checkable_constants {
    ([$($ty:ty),*] { $($no_padding:tt)* } { $($assertions:tt)* }) => {
        $crate::__checkable_constants!(
            [$($ty),*] { $($no_padding)* } { $($assertions)* } { true } { true }
        );
    };
    ([$($ty:ty),*] { $($no_padding:tt)* } { $($assertions:tt)* }
        { $no_bit_scan:expr } { $no_utf8_scan:expr }) => {
        const NO_PADDING: () = {
            $( $crate::checked::__chain_no_padding::<$ty>(); )*
            $($no_padding)*
        };
        const NO_BIT_SCAN: bool =
            $no_bit_scan $( && <$ty as $crate::checked::Checkable>::NO_BIT_SCAN )*;
        const NO_UTF8_SCAN: bool =
            $no_utf8_scan $( && <$ty as $crate::checked::Checkable>::NO_UTF8_SCAN )*;
        const ASSERTIONS: () = {
            $( $crate::checked::__chain_assertions::<$ty>(); )*
            $($assertions)*
        };
    };
}

/// Asserts at compile time that the given types implement [`Checkable`], and
/// that they satisfy the assertions of the types involved (see
/// [`Checkable::ASSERTIONS`]), so that they can be used with the checked
/// methods.
///
/// The assertion is checked by `cargo check`, too, so it is useful to check
/// specific instantiations of generic types, whose attributes
/// `#[epserde(no_padding)]`, `#[epserde(no_bit_scan)]`, and
/// `#[epserde(no_utf8_scan)]` are verified. If a type is not [`Checkable`],
/// the compiler reports which of the types it contains is the culprit. Types
/// with padding are accepted, as they can be used with the checked
/// deserialization methods.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "derive")]
/// # {
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> {
///     #[epserde(force_full_copy)]
///     v: Vec<T>,
/// }
///
/// epserde::assert_checkable!(Holder<u32>, Vec<Holder<u8>>, Option<String>);
/// # }
/// ```
#[macro_export]
macro_rules! assert_checkable {
    ($($ty:ty),+ $(,)?) => {
        $(
            const _: () = <$ty as $crate::checked::Checkable>::ASSERTIONS;
        )+
    };
}

/// Asserts at compile time that the zero-copy types involved in the given
/// types have no padding (see [`Checkable::NO_PADDING`]), so that the given
/// types can be used with all checked methods.
///
/// The macro asserts also what [`assert_checkable!`] asserts.
///
/// The assertion is checked by `cargo check`, too, so it is useful to check
/// specific instantiations of generic types.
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
/// epserde::assert_no_padding!(Counters<4>, Vec<Counters<8>>, Option<String>);
/// # }
/// ```
#[macro_export]
macro_rules! assert_no_padding {
    ($($ty:ty),+ $(,)?) => {
        $(
            const _: () = <$ty as $crate::checked::Checkable>::ASSERTIONS;
            const _: () = <$ty as $crate::checked::Checkable>::NO_PADDING;
        )+
    };
}

/// Asserts at compile time that checked deserialization of the given types
/// does not validate the elements of sequences of zero-copy values (see
/// [`Checkable::NO_BIT_SCAN`]).
///
/// The macro asserts also what [`assert_checkable!`] asserts.
///
/// The assertion is checked by `cargo check`, too, so it is useful to check
/// specific instantiations of generic types.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "derive")]
/// # {
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Data<F> {
///     values: Vec<u64>,
///     flags: F,
/// }
///
/// epserde::assert_no_bit_scan!(Data<bool>, Data<Vec<u8>>);
/// # }
/// ```
#[macro_export]
macro_rules! assert_no_bit_scan {
    ($($ty:ty),+ $(,)?) => {
        $(
            const _: () = <$ty as $crate::checked::Checkable>::ASSERTIONS;
            const _: () = ::core::assert!(
                <$ty as $crate::checked::Checkable>::NO_BIT_SCAN,
                ::core::concat!(
                    "Checked deserialization of ",
                    ::core::stringify!($ty),
                    " validates the elements of a sequence of zero-copy values whose type has invalid bit patterns, in time linear in its length"
                )
            );
        )+
    };
}

/// Asserts at compile time that checked deserialization of the given types
/// does not validate strings (see [`Checkable::NO_UTF8_SCAN`]).
///
/// The macro asserts also what [`assert_checkable!`] asserts.
///
/// The assertion is checked by `cargo check`, too, so it is useful to check
/// specific instantiations of generic types.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "derive")]
/// # {
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Data<T> {
///     values: Vec<u64>,
///     tag: T,
/// }
///
/// epserde::assert_no_utf8_scan!(Data<u32>, Data<Vec<char>>);
/// # }
/// ```
#[macro_export]
macro_rules! assert_no_utf8_scan {
    ($($ty:ty),+ $(,)?) => {
        $(
            const _: () = <$ty as $crate::checked::Checkable>::ASSERTIONS;
            const _: () = ::core::assert!(
                <$ty as $crate::checked::Checkable>::NO_UTF8_SCAN,
                ::core::concat!(
                    "Checked deserialization of ",
                    ::core::stringify!($ty),
                    " checks that strings are valid UTF-8, in time linear in their length"
                )
            );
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
/// A structure with padding compiles, but it cannot be used with checked
/// serialization methods:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct NoPadding { a: u32, b: u32 }
///
/// let _ = [NoPadding { a: 0, b: 0 }].serialize_checked(&mut <AlignedCursor>::new());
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
/// Trailing padding introduced by alignment is rejected, too:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, align(4))]
/// #[epserde(zero_copy)]
/// struct Aligned { a: u32 }
///
/// epserde::assert_no_padding!(Aligned);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, align(8))]
/// #[epserde(zero_copy)]
/// struct OverAligned { a: u32 }
///
/// epserde::assert_no_padding!(OverAligned);
/// ```
///
/// A zero-copy enum whose variants do not fill it has padding:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, u8)]
/// #[epserde(zero_copy)]
/// enum Filled { A(u8), B(bool) }
///
/// epserde::assert_no_padding!(Filled);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, u8)]
/// #[epserde(zero_copy)]
/// enum Short { A(u8), B }
///
/// epserde::assert_no_padding!(Short);
/// ```
///
/// So does a zero-copy enum whose tag is followed by padding:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, u32)]
/// #[epserde(zero_copy)]
/// enum Filled { A(u32), B(u16, u16) }
///
/// epserde::assert_no_padding!(Filled);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C, u8)]
/// #[epserde(zero_copy)]
/// enum Gap { A(u32), B(u16, u16) }
///
/// epserde::assert_no_padding!(Gap);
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
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// #[derive(Epserde)]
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
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// #[derive(Epserde)]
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
/// #[epserde(zero_copy)]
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
/// #[epserde(zero_copy)]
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
/// #[epserde(zero_copy)]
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
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// let o: Option<[Pair<u8, u16>; 2]> = None;
/// let _ = o.serialize_checked(&mut <AlignedCursor>::new());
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
/// let _ = unsafe { Holder { v: vec![] }.serialize_unchecked(&mut <AlignedCursor>::new()) };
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
/// `#[epserde(no_bit_scan)]` rejects at the definition a vector of zero-copy
/// elements with invalid bit patterns, but not single values:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Flags { flags: Vec<u8>, flag: bool, name: String }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Flags { flags: Vec<bool>, flag: bool, name: String }
/// ```
///
/// Also inside a nested type, and for zero-copy structures and enums:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Entry { flag: bool, value: u8 }
///
/// #[derive(Epserde)]
/// struct Inner { entries: Box<[u16]>, entry: Entry }
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Outer { inner: Option<Inner> }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Entry { flag: bool, value: u8 }
///
/// #[derive(Epserde)]
/// struct Inner { entries: Box<[Entry]>, entry: Entry }
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Outer { inner: Option<Inner> }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// enum Kind { A, B }
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Outer { kinds: Vec<Kind> }
/// ```
///
/// The attribute `#[epserde(no_padding)]` reports at the definition the
/// padding of a zero-copy type without parameters:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, no_padding)]
/// struct Packed { a: u32, b: u32 }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, no_padding)]
/// struct Padded { a: u8, b: u32 }
/// ```
///
/// and the padding of the types of the fields:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Packed { a: u32, b: u32 }
///
/// #[derive(Epserde)]
/// #[epserde(no_padding)]
/// struct Outer { v: Vec<Packed> }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padded { a: u8, b: u32 }
///
/// #[derive(Epserde)]
/// #[epserde(no_padding)]
/// struct Outer { v: Vec<Padded> }
/// ```
///
/// On a zero-copy type, `#[epserde(no_bit_scan)]` asserts that the types of
/// its fields accept every bit pattern, so that the elements of a sequence of
/// the type are not validated:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, no_bit_scan)]
/// struct Entry { flag: u8, value: [u8; 3] }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy, no_bit_scan)]
/// struct Entry { flag: u8, value: [bool; 3] }
/// ```
///
/// The instantiations of a generic type used with a checked method are
/// checked against the attributes, also when nested in another type:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> {
///     #[epserde(force_full_copy)]
///     v: Vec<T>,
/// }
///
/// #[derive(Epserde)]
/// struct Outer { h: Holder<u8> }
///
/// let _ = Outer::deserialize_full_checked(&mut &[0_u8; 0][..]);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> {
///     #[epserde(force_full_copy)]
///     v: Vec<T>,
/// }
///
/// #[derive(Epserde)]
/// struct Outer { h: Holder<bool> }
///
/// let _ = Outer::deserialize_full_checked(&mut &[0_u8; 0][..]);
/// ```
///
/// The chaining goes through the implementations for standard types, too:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> {
///     #[epserde(force_full_copy)]
///     v: Vec<T>,
/// }
///
/// let _ = <Vec<Option<Holder<u8>>>>::deserialize_full_checked(&mut &[0_u8; 0][..]);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> {
///     #[epserde(force_full_copy)]
///     v: Vec<T>,
/// }
///
/// let _ = <Vec<Option<Holder<bool>>>>::deserialize_full_checked(&mut &[0_u8; 0][..]);
/// ```
///
/// For generic types, the field types not involving parameters are checked
/// at the definition:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: Vec<u8>, t: T }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: Vec<char>, t: T }
/// ```
///
/// `#[epserde(no_utf8_scan)]` rejects strings at the definition:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_utf8_scan)]
/// enum Tag { A(Vec<char>), B { id: u64 } }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_utf8_scan)]
/// enum Tag { A(Vec<char>), B { id: Box<str> } }
/// ```
///
/// [`assert_no_padding!`] rejects an instantiation that has padding:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// epserde::assert_no_padding!(Pair<u32, u32>, Vec<Pair<u16, u16>>);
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
/// epserde::assert_no_padding!(Pair<u32, u32>, Vec<Pair<u8, u16>>);
/// ```
///
/// [`assert_no_bit_scan!`] and [`assert_no_utf8_scan!`] check
/// instantiations:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Holder<T> { #[epserde(force_full_copy)] v: Vec<T> }
///
/// epserde::assert_no_bit_scan!(Holder<u32>, Holder<Option<bool>>);
/// epserde::assert_no_utf8_scan!(Holder<u32>, Holder<char>);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Holder<T> { #[epserde(force_full_copy)] v: Vec<T> }
///
/// epserde::assert_no_bit_scan!(Holder<u32>, Holder<bool>);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Holder<T> { #[epserde(force_full_copy)] v: Vec<T> }
///
/// epserde::assert_no_utf8_scan!(Holder<u32>, Holder<String>);
/// ```
///
/// [`assert_no_padding!`]: crate::assert_no_padding
/// [`assert_no_bit_scan!`]: crate::assert_no_bit_scan
/// [`assert_no_utf8_scan!`]: crate::assert_no_utf8_scan
#[cfg(all(doctest, feature = "derive", feature = "std"))]
pub struct CompileChecks;
