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
//! trait [`Checkable`], which the standard types implement, and which the types
//! deriving [`Epserde`] implement whenever the types of their fields do: no
//! annotation is necessary.
//!
//! In checked mode, deserialization validates the data it reads:
//!
//! - some zero-copy types have _invalid bit patterns_, that is, sequences of
//!   bytes that do not represent a value: they are [`bool`], [`char`], the
//!   nonzero integer types, zero-copy enums, and zero-copy structures, arrays,
//!   and tuples containing them. Their values are validated, also when ε-copy
//!   deserialization references them in place (e.g., as the elements of a
//!   vector);
//!
//! - strings are checked to be valid UTF-8.
//!
//! All other zero-copy types, such as the primitive numeric types and zero-copy
//! structures containing only such types, accept every bit pattern, so their
//! values are not inspected.
//!
//! The _unchecked_ methods of [`Serialize`] and [`Deserialize`] (whose names
//! end with `_unchecked`) are available for all types, but they are unsafe, as
//! they perform no validation. The two families of methods use the same format,
//! so data serialized by either can be deserialized by the other. Their speed
//! can differ only in deserialization: in serialization there is nothing to
//! validate, and the checked methods perform the same operations as the
//! unchecked ones.
//!
//! Memory mapping a file ([`Deserialize::mmap_checked`]) is still unsafe, as
//! the file might be modified while it is mapped; its only safety requirement
//! is that this does not happen. The other methods loading from a file copy it
//! into private memory, and are safe.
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
//! # Linear-time validation
//!
//! Validating a single value takes time bounded by the size of its type, but
//! the following data is _scanned_, that is, validated in time linear in its
//! length:
//!
//! - the elements of the vectors, boxed slices, and slices whose zero-copy
//!   element type has invalid bit patterns (e.g., `Vec<bool>`, `Vec<char>`, or
//!   a vector of zero-copy structures with a [`bool`] field);
//!
//! - strings.
//!
//! In particular, when deserializing from a memory-mapped file, the pages
//! containing the bytes to validate are read. Sequences whose zero-copy element
//! type accepts every bit pattern are not scanned, so their ε-copy
//! deserialization takes constant time, as usual.
//!
//! The attribute `#[epserde(no_bit_scan)]` asserts that the sequences contained
//! in a type are not scanned, and the attribute `#[epserde(no_utf8_scan)]`
//! asserts that a type contains no strings to scan (see [assertions]), so that
//! a modification of the type, or of the types it contains, cannot introduce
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
//! These bounds hold for the standard types and for the types deriving
//! [`Epserde`]: if a zero-copy type has a hand-written implementation of
//! [`CopyType::is_valid_bits`], validating its values, and those of the types
//! containing it, takes the time required by the implementation.
//!
//! # Memory usage
//!
//! Checked deserialization uses memory proportional to the length of the
//! input, with a constant depending on the types involved, also when the input
//! contains corrupted lengths of vectors, boxed slices, or strings (apart from a
//! few pathological cases, such as ε-copy deserialization of vectors whose
//! deep-copy elements contain only zero-sized zero-copy values): a vector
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
//! The padding bytes of a zero-copy structure (e.g., the three bytes after a
//! [`u8`] field followed by a [`u32`] field in a `repr(C)` structure) are
//! uninitialized, so they cannot be written by serialization: accessing them is
//! undefined behavior, and they might contain the previous content of the
//! memory holding the structure (e.g., a password or a key). Thus, when
//! serializing a zero-copy type with padding, both the checked and the
//! unchecked methods replace padding bytes with zeros; in particular,
//! serializing the same value always yields the same bytes:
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
//! let v = vec![Padded { a: 1, b: u32::MAX }];
//! let mut cursor = <AlignedCursor>::new();
//! v.serialize_checked(&mut cursor)?;
//! // The padding bytes are zero
//! assert!(cursor.as_bytes().ends_with(&[1, 0, 0, 0, 255, 255, 255, 255]));
//!
//! let eps = <Vec<Padded>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps, v.as_slice());
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "derive", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! For a zero-copy enum with fields, the bytes between the tag and the fields,
//! and those following the fields of a variant that is shorter than the enum,
//! are padding, too. Deserialization does not inspect padding bytes, which
//! accept every value.
//!
//! To replace padding bytes, ε-serde copies the values, a chunk at a time, to a
//! buffer, whose size is at most 128 KiB plus the size of a value (less, if
//! there is not enough memory). The values of types without padding are written
//! directly from memory, which is faster: serializing large vectors of
//! structures with padding can be up to twice as slow, and small enums with
//! fields can be slower.
//!
//! If serialization speed is important, replace the padding with explicit
//! fields. The attribute `#[epserde(no_padding)]` asserts that the zero-copy
//! types involved in a type have no padding (see [assertions]), so that a
//! modification of the type, or of the types it contains, cannot introduce
//! padding by mistake: for example, it would make the definition of `Padded`
//! above a compile-time error.
//!
//! Note that adding fields changes the [type hash], even if the memory layout
//! is the same, so data serialized with the original definition cannot be
//! deserialized with the new one: to convert existing data, deserialize it with
//! the original definition, copy the values into the new structure, and
//! serialize the result.
//!
//! # Assertions
//!
//! Four [attributes] of the [`Epserde`] derive macro, and four corresponding
//! macros, assert properties of types at compile time:
//!
//! - `#[epserde(checkable)]` and [`assert_checkable!`] assert that the type can
//!   be used with the checked methods, that is, that it implements
//!   [`Checkable`];
//!
//! - `#[epserde(no_padding)]` and [`assert_no_padding!`] assert that the
//!   zero-copy types involved have no padding, so that serialization writes
//!   their values directly, without copying them (see
//!   [`Checkable::NO_PADDING`]);
//!
//! - `#[epserde(no_bit_scan)]` and [`assert_no_bit_scan!`] assert that checked
//!   deserialization of the type does not scan vectors, boxed slices, or slices
//!   of zero-copy values, that is, that their element types accept every bit
//!   pattern (see [`Checkable::NO_BIT_SCAN`]);
//!
//! - `#[epserde(no_utf8_scan)]` and [`assert_no_utf8_scan!`] assert that
//!   checked deserialization of the type does not scan strings (see
//!   [`Checkable::NO_UTF8_SCAN`]).
//!
//! The last three attributes and macros assert also what the first one does, so
//! it is not necessary to combine them with it.
//!
//! A zero-copy type contains neither sequences nor strings. Thus, on such a
//! type `#[epserde(no_bit_scan)]` asserts instead that the type accepts every
//! bit pattern, so that sequences of the type are not scanned (the
//! corresponding macro assertion is `assert_no_bit_scan!(Vec<T>)`); it cannot
//! be used on zero-copy enums, whose tags have invalid bit patterns. The
//! attribute `#[epserde(no_utf8_scan)]` cannot be used on zero-copy types.
//!
//! If an assertion does not hold, the compiler reports an error pointing at the
//! field whose type violates it (or at the type, if the type itself has
//! padding). In particular, if a checked method is not available for a type
//! deriving [`Epserde`], add `#[epserde(checkable)]` to the type to find the
//! field whose type is not [`Checkable`].
//!
//! The attributes are checked when the type is defined, also by `cargo check`,
//! on the types of the fields not involving type or const parameters. What
//! depends on such parameters is checked on the instantiations used with a
//! checked method, also when the type is contained in another type: since this
//! happens after monomorphization, the error is reported by `cargo build`, and
//! not by `cargo check`. The macros are always checked by `cargo check`, too,
//! so they are useful to check specific instantiations of generic types.
//!
//! The attributes of the types involved are checked, too (see
//! [`Checkable::ASSERTIONS`]): for example, if a type `Holder<T>` containing a
//! `Vec<T>` has the attribute `#[epserde(no_bit_scan)]`, any of the four
//! attributes reports a field of type `Holder<bool>`.
//!
//! # Reserialization
//!
//! For the standard types and for types deriving [`Epserde`], the
//! deserialization type of a [`Checkable`] type is [`Checkable`], too, as the
//! references, slices, and string slices introduced by ε-copy deserialization
//! are [`Checkable`] whenever the types they replace are. Thus, a value ε-copy
//! deserialized from the output of a serialization can be serialized again with
//! the checked methods, yielding the same bytes (except for types containing
//! the deprecated [`PhantomDeserData`], as replacing its type parameter changes
//! the serialization type).
//!
//! # Hand-written code
//!
//! A type with hand-written (de)serialization code, or coming from a crate that
//! does not derive [`Epserde`], is [`Checkable`] only if it implements the
//! trait, which its author can do if the code satisfies its requirements. The
//! constants of the trait are usually defined with the macro
//! [`checkable_constants!`], given the types the code relies upon. A type
//! containing a type that is not [`Checkable`] is not [`Checkable`] either.
//!
//! The header of the serialized data is checked as usual, so type mismatches
//! are detected as errors. However, the soundness of checked deserialization
//! does not depend on the header, so hand-written code must be sound also if
//! the data was not generated by serializing the same type.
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
//! [assertions]: #assertions
//! [attributes]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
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
///   given the types the code relies upon, so that [`NO_PADDING`],
///   [`NO_BIT_SCAN`], and [`NO_UTF8_SCAN`] are the conjunctions of the
///   constants of those types (and `false` if the type itself has padding, or
///   if the code itself performs the corresponding validation in linear time,
///   which the macro must be told), and the assertions of the attributes of the
///   [`Epserde`] derive macro on the instantiations of generic types are
///   evaluated, too.
///
/// - A type that cannot be deserialized in some way (e.g., full-copy) can
///   panic, but it should rather return an error (e.g.,
///   [`FullCopyUnsupported`]).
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
/// - serializing a value of the type is sound, and writes only initialized
///   bytes.
///
/// For the first guarantee, if the deserialization code passes to other code a
/// backend wrapping the one it received, the wrapper must forward
/// [`ReadWithPos::is_checked`]; if it creates a backend (e.g., for part of its
/// input), the backend must be in checked mode whenever the one it received is
/// (see [`SliceWithPos::new_checked`] and [`ReaderWithPos::new_checked`]).
///
/// For a zero-copy type, the deserialization code of ε-serde validates values
/// read in checked mode using [`CopyType::is_valid_bits`], unless
/// [`CopyType::ANY_BITS`] is `true`: thus, for the first guarantee, the two
/// items must be correct for the type, and their default values are correct
/// only if every bit pattern is a valid value of the type. Analogously, the
/// serialization code of ε-serde replaces the padding bytes of the type with
/// zeros using [`CopyType::clear_padding`], unless [`CopyType::NO_PADDING`] is
/// `true`: thus, for the second guarantee, the two items must be correct for
/// the type, and their default values are correct only if the type has no
/// padding.
///
/// The constants of this trait do not affect safety.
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
/// [`FullCopyUnsupported`]: crate::deser::Error::FullCopyUnsupported
/// [`DeserInner`]: crate::deser::DeserInner
/// [advanced example]: crate#example-advanced-structures-containing-references
/// [`CopyType::is_valid_bits`]: crate::traits::CopyType::is_valid_bits
/// [`CopyType::ANY_BITS`]: crate::traits::CopyType::ANY_BITS
/// [`CopyType::clear_padding`]: crate::traits::CopyType::clear_padding
/// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not support checked (de)serialization",
    label = "`{Self}` is not `Checkable`",
    note = "types deriving `Epserde` are `Checkable` when the types of all their fields are; types with hand-written (de)serialization code are `Checkable` only if they implement it (the macro `epserde::checkable_constants!` defines the constants of the implementation)",
    note = "to find which field is not `Checkable`, add `#[epserde(checkable)]` to the types deriving `Epserde` you are interested in",
    note = "see https://docs.rs/epserde/latest/epserde/checked/ for more information"
)]
pub unsafe trait Checkable {
    /// Whether the zero-copy types involved have no padding, so that
    /// serialization writes their values directly, without copying them to
    /// replace padding bytes with zeros.
    ///
    /// The value is the conjunction of the constants of the types involved; for
    /// zero-copy types, it is the same as that of [`CopyType::NO_PADDING`],
    /// which concerns only the bytes of the type itself.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#structures-with-padding
    /// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
    const NO_PADDING: bool;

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

/// Evaluates [`Checkable::ASSERTIONS`] for the given type, when the calling
/// constant is evaluated. Used by [`checkable_constants!`] and by the code
/// generated by the Epserde derive macro.
///
/// Naming the constant of a type without parameters, as in `<Holder<bool> as
/// Checkable>::ASSERTIONS`, evaluates it at the definition of the calling
/// constant; a call to this function, instead, is evaluated only when the
/// calling constant is, so a type violating the assertions is reported only
/// when the type containing it is used with a checked method.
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
/// [`NO_PADDING`], [`NO_BIT_SCAN`], and [`NO_UTF8_SCAN`] as the conjunctions of
/// the constants of the types, and [`ASSERTIONS`] as a constant evaluating
/// those of the types when it is evaluated. With no types, the constants are
/// `true` and assert nothing.
///
/// After a semicolon, you can add one or more of the following options,
/// separated by commas:
///
/// - `no_padding = <Self as CopyType>::NO_PADDING`, if the implementing type is
///   a zero-copy type (see [`CopyType::NO_PADDING`]);
///
/// - `no_bit_scan = false`, if the code of the implementing type itself
///   validates in linear time the elements of sequences of zero-copy values
///   whose type has invalid bit patterns;
///
/// - `no_utf8_scan = false`, if the code of the implementing type itself
///   validates strings.
///
/// The values, which can be any constant Boolean expression, are combined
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
/// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
/// [`NO_PADDING`]: Checkable::NO_PADDING
/// [`NO_BIT_SCAN`]: Checkable::NO_BIT_SCAN
/// [`NO_UTF8_SCAN`]: Checkable::NO_UTF8_SCAN
/// [`ASSERTIONS`]: Checkable::ASSERTIONS
#[macro_export]
macro_rules! checkable_constants {
    ($($ty:ty),* ; $($name:ident = $value:expr),+ $(,)?) => {
        $crate::__checkable_constants!(
            [$($ty),*]
            { true $(&& $crate::__checkable_option!(no_padding $name $value))+ }
            {}
            { true $(&& $crate::__checkable_option!(no_bit_scan $name $value))+ }
            { true $(&& $crate::__checkable_option!(no_utf8_scan $name $value))+ }
        );
    };
    ($($ty:ty),* $(,)?) => {
        $crate::__checkable_constants!([$($ty),*] { true } {});
    };
}

/// Expands to the given value if the two given names of options of
/// [`checkable_constants!`] are the same, and to `true` if they are different.
#[doc(hidden)]
#[macro_export]
macro_rules! __checkable_option {
    (no_padding no_padding $value:expr) => {
        $value
    };
    (no_bit_scan no_bit_scan $value:expr) => {
        $value
    };
    (no_utf8_scan no_utf8_scan $value:expr) => {
        $value
    };
    ($option:ident no_padding $value:expr) => {
        true
    };
    ($option:ident no_bit_scan $value:expr) => {
        true
    };
    ($option:ident no_utf8_scan $value:expr) => {
        true
    };
}

/// Defines the constants of [`Checkable`] chaining those of the given types,
/// as [`checkable_constants!`] does, combining by conjunction the first given
/// expression with the constant [`Checkable::NO_PADDING`], appending the given
/// statements to the constant [`Checkable::ASSERTIONS`], and combining by
/// conjunction the given optional expressions with the constants
/// [`Checkable::NO_BIT_SCAN`] and [`Checkable::NO_UTF8_SCAN`]. Used by
/// [`checkable_constants!`] and by the Epserde derive macro, which passes the
/// check of the layout of zero-copy types and the assertions of the attributes
/// on the instantiations of generic types.
#[doc(hidden)]
#[macro_export]
macro_rules! __checkable_constants {
    ([$($ty:ty),*] { $no_padding:expr } { $($assertions:tt)* }) => {
        $crate::__checkable_constants!(
            [$($ty),*] { $no_padding } { $($assertions)* } { true } { true }
        );
    };
    ([$($ty:ty),*] { $no_padding:expr } { $($assertions:tt)* }
        { $no_bit_scan:expr } { $no_utf8_scan:expr }) => {
        const NO_PADDING: bool =
            $no_padding $( && <$ty as $crate::checked::Checkable>::NO_PADDING )*;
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
/// the compiler reports which of the types it contains is the culprit.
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

/// Asserts that a Boolean constant of [`Checkable`] is true for the given
/// types, and evaluates their assertions. The string literals are the text
/// before and after the name of the type in the error message.
#[doc(hidden)]
#[macro_export]
macro_rules! __assert_checkable_constant {
    ($constant:ident, $before:literal, $after:literal, $($ty:ty),+) => {
        $(
            const _: () = <$ty as $crate::checked::Checkable>::ASSERTIONS;
            const _: () = ::core::assert!(
                <$ty as $crate::checked::Checkable>::$constant,
                ::core::concat!($before, ::core::stringify!($ty), $after)
            );
        )+
    };
}

/// Asserts at compile time that the zero-copy types involved in the given
/// types have no padding (see [`Checkable::NO_PADDING`]), so that serialization
/// writes their values directly, without copying them.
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
        $crate::__assert_checkable_constant!(
            NO_PADDING,
            "Serialization of ",
            " copies zero-copy values to replace their padding with zeros",
            $($ty),+
        );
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
        $crate::__assert_checkable_constant!(
            NO_BIT_SCAN,
            "Checked deserialization of ",
            " validates the elements of a sequence of zero-copy values whose type has invalid bit patterns, in time linear in its length",
            $($ty),+
        );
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
        $crate::__assert_checkable_constant!(
            NO_UTF8_SCAN,
            "Checked deserialization of ",
            " checks that strings are valid UTF-8, in time linear in their length",
            $($ty),+
        );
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
/// A structure with padding can be used with the checked serialization methods,
/// but not with `assert_no_padding!`:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct NoPadding { a: u32, b: u32 }
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Padding { a: u8, b: u32 }
///
/// let _ = [Padding { a: 0, b: 0 }].serialize_checked(&mut <AlignedCursor>::new());
/// epserde::assert_no_padding!([NoPadding; 1]);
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
/// epserde::assert_no_padding!([Padding; 1]);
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
/// An instantiation with padding of a generic type with the attribute
/// `#[epserde(no_padding)]` is rejected when it is serialized, also if the
/// padding is in the elements of a vector:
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
/// #[epserde(no_padding)]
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
/// #[epserde(no_padding)]
/// struct Holder<P> { p: P }
///
/// let h = Holder { p: vec![Pair { a: 1_u8, b: 2_u32 }] };
/// let _ = h.serialize_checked(&mut <AlignedCursor>::new());
/// ```
///
/// The same happens when it is deserialized:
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
/// #[epserde(no_padding)]
/// struct Holder<P> { p: P }
///
/// type T = Holder<Pair<u32, u32>>;
/// let _ = T::deserialize_full_checked(&mut &[0_u8; 0][..]);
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
/// #[epserde(no_padding)]
/// struct Holder<P> { p: P }
///
/// type T = Holder<Pair<u8, u32>>;
/// let _ = T::deserialize_full_checked(&mut &[0_u8; 0][..]);
/// ```
///
/// The padding is found also in the elements of a boxed slice, or of an array
/// inside an option:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// epserde::assert_no_padding!(Box<[Pair<u32, u32>]>);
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
/// epserde::assert_no_padding!(Box<[Pair<u8, u32>]>);
/// ```
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// struct Pair<A: ZeroCopy, B: ZeroCopy> { a: A, b: B }
///
/// epserde::assert_no_padding!(Option<[Pair<u32, u32>; 2]>);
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
/// epserde::assert_no_padding!(Option<[Pair<u8, u32>; 2]>);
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
/// The methods loading data into memory require the alignment of a type to
/// be a power of two:
///
/// ```
/// use epserde::prelude::*;
/// use epserde::deser::{self, ReadWithPos, SliceWithPos};
/// use epserde::ser::{self, WriteWithNames};
///
/// struct HandWritten;
///
/// unsafe impl CopyType for HandWritten {
///     type Copy = Deep;
/// }
/// impl TypeHash for HandWritten {
///     fn type_hash(_hasher: &mut impl core::hash::Hasher) {}
/// }
/// impl AlignHash for HandWritten {
///     fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
/// }
/// impl SerInner for HandWritten {
///     type SerType = Self;
///     const IS_ZERO_COPY: bool = false;
///     unsafe fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         Ok(())
///     }
/// }
/// impl HasDeserType for HandWritten {
///     type DeserType<'a> = Self;
///     epserde::check_covariance!();
/// }
/// impl DeserInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 128;
///     unsafe fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> deser::Result<Self> {
///         Ok(Self)
///     }
///     unsafe fn _deser_eps_inner<'a>(_backend: &mut SliceWithPos<'a>) -> deser::Result<Self> {
///         Ok(Self)
///     }
/// }
/// unsafe impl Checkable for HandWritten {
///     epserde::checkable_constants!();
/// }
///
/// let _ = HandWritten::read_mem_checked(&[][..], 0);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
/// use epserde::deser::{self, ReadWithPos, SliceWithPos};
/// use epserde::ser::{self, WriteWithNames};
///
/// struct HandWritten;
///
/// unsafe impl CopyType for HandWritten {
///     type Copy = Deep;
/// }
/// impl TypeHash for HandWritten {
///     fn type_hash(_hasher: &mut impl core::hash::Hasher) {}
/// }
/// impl AlignHash for HandWritten {
///     fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
/// }
/// impl SerInner for HandWritten {
///     type SerType = Self;
///     const IS_ZERO_COPY: bool = false;
///     unsafe fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         Ok(())
///     }
/// }
/// impl HasDeserType for HandWritten {
///     type DeserType<'a> = Self;
///     epserde::check_covariance!();
/// }
/// impl DeserInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 100;
///     unsafe fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> deser::Result<Self> {
///         Ok(Self)
///     }
///     unsafe fn _deser_eps_inner<'a>(_backend: &mut SliceWithPos<'a>) -> deser::Result<Self> {
///         Ok(Self)
///     }
/// }
/// unsafe impl Checkable for HandWritten {
///     epserde::checkable_constants!();
/// }
///
/// let _ = HandWritten::read_mem_checked(&[][..], 0);
/// ```
///
/// [`assert_no_padding!`]: crate::assert_no_padding
/// [`assert_no_bit_scan!`]: crate::assert_no_bit_scan
/// [`assert_no_utf8_scan!`]: crate::assert_no_utf8_scan
#[cfg(all(doctest, feature = "derive", feature = "std"))]
pub struct CompileChecks;
