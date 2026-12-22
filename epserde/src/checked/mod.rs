/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Safe serialization and deserialization.
//!
//! The methods of [`Serialize`] and the _checked_ methods of
//! [`DeserializeFull`] and [`DeserializeEps`] (e.g.,
//! [`DeserializeEps::deserialize_eps`]) are safe: arbitrary input bytes cannot
//! cause undefined behavior, but at most an error, a panic, or a value
//! different from the one that was serialized. They are available for all
//! types: no annotation is necessary.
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
//! The _unchecked_ methods of [`DeserializeFull`] and [`DeserializeEps`] (whose
//! names end with `_unchecked`) are unsafe, as they perform no validation. The
//! two families of methods read the same format. In serialization there is
//! nothing to validate.
//!
//! Memory mapping a file ([`DeserializeEps::mmap`]) is still unsafe, as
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
//! shape.serialize(&mut cursor)?;
//!
//! // No unsafe code: points is ε-copy deserialized as a &[Point], and
//! // flags is full-copy deserialized as a Vec<bool>, with validated elements
//! let eps = <Shape<Vec<Point>>>::deserialize_eps(cursor.as_bytes())?;
//! assert_eq!(eps.points, shape.points.as_slice());
//! assert_eq!(eps.name, "segment");
//! assert_eq!(eps.flags, &[true, false]);
//!
//! // Corrupting a boolean yields an error
//! let mut bytes = cursor.as_bytes().to_vec();
//! *bytes.last_mut().unwrap() = 2;
//! let mut reader = std::io::Cursor::new(&bytes);
//! assert!(<Shape<Vec<Point>>>::deserialize_full(&mut reader).is_err());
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
//! // A tag string is fine, but data must not be scanned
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
//! [`ZeroCopy::is_valid_bits`], validating its values, and those of the types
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
//! A corrupted length usually causes an error when the end of the input is
//! reached. This does not happen for vectors and boxed slices of deep-copy
//! values occupying no bytes in the serialized data (e.g., instances of a
//! structure without fields): deserialization returns as many values as the
//! length specifies, and takes time proportional to it, however short the input
//! is. Avoid such types if the input is not trusted.
//!
//! The length of the input is available to ε-copy deserialization (and thus
//! to the methods returning a [`MemCase`]), to [`DeserializeFull::load_full`]
//! (as the length of the file), and to [`DeserializeFull::read_full`] (as the
//! size passed by the caller, so a wrong one gives a different bound). In these
//! cases, a vector of zero-copy values is allocated at once, and read with a
//! single operation, so its checked full-copy deserialization is about as fast
//! as the unchecked one, if its values are not validated. A vector of deep-copy
//! values is allocated at once if its size in memory is not greater than the
//! length of the input, but it might be greater, as the serialized form of a
//! deep-copy value can be shorter than the value (e.g., that of `None` is a
//! single byte): in this case, the vector grows as its elements are read.
//!
//! [`DeserializeFull::deserialize_full`] reads from a generic reader, whose
//! length is not available, so it reads vectors of zero-copy values in chunks,
//! which is slower: if you know the length of the input, use
//! [`DeserializeFull::read_full`], or [`DeserializeFull::load_full`] for the
//! content of a file.
//!
//! [`DeserializeEps::read_mem`] and [`DeserializeEps::load_mem`] read the data
//! with a single operation into zeroed memory, as safe code cannot pass
//! uninitialized memory to a reader. Usually, zeroing has no cost for large
//! sizes, as the operating system provides memory that is already zeroed, but it
//! has a cost if the allocator reuses memory that has been freed. The unsafe
//! methods [`DeserializeEps::read_mem_unchecked`] and
//! [`DeserializeEps::load_mem_unchecked`] do not zero the memory, but they do not
//! validate the data, either.
//!
//! # Structures with padding
//!
//! The padding bytes of a zero-copy structure (e.g., the three bytes after a
//! [`u8`] field followed by a [`u32`] field in a `repr(C)` structure) are
//! uninitialized, so they cannot be written by serialization: accessing them is
//! undefined behavior, and they might contain the previous content of the
//! memory holding the structure (e.g., a password or a key). Thus, when
//! serializing a zero-copy type with padding, padding bytes are replaced with
//! zeros; in particular, serializing the same value with the same version of
//! the compiler always yields the same bytes (the header contains the name of
//! the type returned by [`core::any::type_name`], which might change with the
//! version of the compiler):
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
//! v.serialize(&mut cursor)?;
//! // The padding bytes are zero
//! assert!(cursor.as_bytes().ends_with(&[1, 0, 0, 0, 255, 255, 255, 255]));
//!
//! let eps = <Vec<Padded>>::deserialize_eps(cursor.as_bytes())?;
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
//! Three [attributes] of the [`Epserde`] derive macro, and three corresponding
//! macros, assert properties of types at compile time:
//!
//! - `#[epserde(no_padding)]` and [`assert_no_padding!`] assert that the
//!   zero-copy types involved have no padding, so that serialization writes
//!   their values directly, without copying them (see
//!   [`SerInner::NO_PADDING`]);
//!
//! - `#[epserde(no_bit_scan)]` and [`assert_no_bit_scan!`] assert that checked
//!   deserialization of the type does not scan vectors, boxed slices, or slices
//!   of zero-copy values, that is, that their element types accept every bit
//!   pattern (see [`SerInner::NO_BIT_SCAN`]);
//!
//! - `#[epserde(no_utf8_scan)]` and [`assert_no_utf8_scan!`] assert that
//!   checked deserialization of the type does not scan strings (see
//!   [`SerInner::NO_UTF8_SCAN`]).
//!
//! A zero-copy type contains no vectors, boxed slices, slices, or strings.
//! Thus, on such a type `#[epserde(no_bit_scan)]` asserts instead that the type
//! accepts every bit pattern, so that sequences of the type are not scanned
//! (the corresponding macro assertion is `assert_no_bit_scan!(Vec<T>)`); it
//! cannot be used on zero-copy enums, whose tags have invalid bit patterns. The
//! attribute `#[epserde(no_utf8_scan)]` cannot be used on zero-copy types.
//!
//! If an assertion does not hold, the compiler reports an error pointing at the
//! field whose type violates it (or at the type, if the type itself has
//! padding).
//!
//! The attributes are checked when the type is defined, also by `cargo check`,
//! on the types of the fields not involving type or const parameters. What
//! depends on such parameters is checked on the instantiations used with a
//! serialization method or a checked deserialization method, also when the type
//! is contained in another type: since this happens after monomorphization, the
//! error is reported by `cargo build`, and not by `cargo check`. The macros are
//! always checked by `cargo check`, too, so they are useful to check specific
//! instantiations of generic types.
//!
//! The attributes of the types involved are checked, too (see
//! [`SerInner::ASSERTIONS`]): for example, if a type `Holder<T>` containing a
//! `Vec<T>` has the attribute `#[epserde(no_bit_scan)]`, the attributes of a
//! type with a field of type `Holder<bool>` report an error.
//!
//! # Re-serialization
//!
//! A value deserialized, full-copy or ε-copy, from the output of a
//! serialization can be serialized again with the same version of the
//! compiler, yielding the same bytes.
//!
//! # Hand-written code
//!
//! A hand-written implementation of [`SerInner`] defines the constants on
//! which the assertions are based with the macro [`chain_constants!`], given
//! the types its code relies upon.
//!
//! Hand-written deserialization code that creates a backend (e.g., for part of
//! its input) uses [`ReadWithPos::slice_in_mode`] or
//! [`ReadWithPos::reader_in_mode`], which return a backend in the mode of the
//! one the code received.
//!
//! The header of the serialized data is checked as usual, so type mismatches
//! are detected as errors. However, the soundness of checked deserialization
//! does not depend on the header: in checked mode (see
//! [`ReadWithPos::CHECKED`]), hand-written code performing unsafe operations
//! must validate what it reads, as the data might not have been generated by
//! serializing the same type.
//!
//! For a hand-written zero-copy type, the deserialization code of ε-serde
//! validates values read in checked mode using [`ZeroCopy::is_valid_bits`],
//! unless [`ZeroCopy::ANY_BITS`] is `true`, and the serialization code replaces
//! the padding bytes of the type with zeros using
//! [`ZeroCopy::clear_padding_bytes`], unless [`ZeroCopy::NO_PADDING_BYTES`] is
//! `true`. The correctness of the four items is part of the contract of the
//! unsafe trait [`ZeroCopy`].
//!
//! [`Serialize`]: crate::ser::Serialize
//! [`Deserialize`]: crate::deser::Deserialize
//! [`DeserializeFull`]: crate::deser::DeserializeFull
//! [`DeserializeEps`]: crate::deser::DeserializeEps
//! [`DeserializeEps::deserialize_eps`]: crate::deser::DeserializeEps::deserialize_eps
//! [`DeserializeEps::mmap`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.mmap
//! [`DeserializeEps::read_mem`]: crate::deser::DeserializeEps::read_mem
//! [`DeserializeEps::load_mem`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mem
//! [`DeserializeEps::read_mem_unchecked`]: crate::deser::DeserializeEps::read_mem_unchecked
//! [`DeserializeEps::load_mem_unchecked`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mem_unchecked
//! [`DeserializeFull::load_full`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html#method.load_full
//! [`DeserializeFull::read_full`]: crate::deser::DeserializeFull::read_full
//! [`DeserializeFull::deserialize_full`]: crate::deser::DeserializeFull::deserialize_full
//! [`MemCase`]: crate::deser::MemCase
//! [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
//! [`ZeroCopy`]: crate::traits::ZeroCopy
//! [`ZeroCopy::is_valid_bits`]: crate::traits::ZeroCopy::is_valid_bits
//! [`ZeroCopy::ANY_BITS`]: crate::traits::ZeroCopy::ANY_BITS
//! [`ZeroCopy::clear_padding_bytes`]: crate::traits::ZeroCopy::clear_padding_bytes
//! [`ZeroCopy::NO_PADDING_BYTES`]: crate::traits::ZeroCopy::NO_PADDING_BYTES
//! [`SerInner`]: crate::ser::SerInner
//! [`SerInner::NO_PADDING`]: crate::ser::SerInner::NO_PADDING
//! [`SerInner::NO_BIT_SCAN`]: crate::ser::SerInner::NO_BIT_SCAN
//! [`SerInner::NO_UTF8_SCAN`]: crate::ser::SerInner::NO_UTF8_SCAN
//! [`SerInner::ASSERTIONS`]: crate::ser::SerInner::ASSERTIONS
//! [`ReadWithPos::CHECKED`]: crate::deser::ReadWithPos::CHECKED
//! [`ReadWithPos::slice_in_mode`]: crate::deser::ReadWithPos::slice_in_mode
//! [`ReadWithPos::reader_in_mode`]: crate::deser::ReadWithPos::reader_in_mode
//! [`assert_no_padding!`]: crate::assert_no_padding
//! [`chain_constants!`]: crate::chain_constants
//! [`assert_no_bit_scan!`]: crate::assert_no_bit_scan
//! [`assert_no_utf8_scan!`]: crate::assert_no_utf8_scan
//! [assertions]: #assertions
//! [attributes]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
//! [type hash]: crate::traits::TypeHash

use crate::ser::SerInner;

/// Evaluates [`SerInner::ASSERTIONS`] for the given type, when the calling
/// constant is evaluated. Used by [`chain_constants!`] and by the code
/// generated by the Epserde derive macro.
///
/// Naming the constant of a type without parameters, as in `<Holder<bool> as
/// SerInner>::ASSERTIONS`, evaluates it at the definition of the calling
/// constant; a call to this function, instead, is evaluated only when the
/// calling constant is, so a type violating the assertions is reported only
/// when the type containing it is used with a safe method.
///
/// [`chain_constants!`]: crate::chain_constants
#[doc(hidden)]
pub const fn __chain_assertions<T: SerInner + ?Sized>() {
    T::ASSERTIONS
}

/// Defines the constants of [`SerInner`] in a hand-written implementation,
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
/// - `no_padding = <Self as ZeroCopy>::NO_PADDING_BYTES`, if the implementing
///   type is a zero-copy type, as the two constants must be equal (see
///   [`ZeroCopy::NO_PADDING_BYTES`]);
///
/// - `no_bit_scan = false`, if the code of the implementing type itself
///   validates in linear time the elements of sequences of zero-copy values
///   whose type has invalid bit patterns;
///
/// - `no_utf8_scan = false`, if the code of the implementing type itself
///   validates strings.
///
/// The values, which can be any constant Boolean expression, are combined
/// by conjunction with the constants of the types. Other options are errors.
/// The list of types can be empty (e.g., `chain_constants!(; no_utf8_scan =
/// false)`).
///
/// # Examples
///
/// ```
/// use epserde::prelude::*;
/// use epserde::ser::{self, WriteWithNames};
///
/// struct Data<'a> {
///     bytes: &'a [u8],
///     name: String,
/// }
///
/// impl SerInner for Data<'_> {
///     type SerType = Self;
///     epserde::chain_constants!(&[u8], String);
///
///     fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         backend.write("bytes", &self.bytes)?;
///         backend.write("name", &self.name)
///     }
/// }
///
/// assert!(<Data as SerInner>::NO_BIT_SCAN);
/// assert!(!<Data as SerInner>::NO_UTF8_SCAN);
/// ```
///
/// A type whose deserialization code (not shown) checks itself that its bytes
/// are valid UTF-8:
///
/// ```
/// use epserde::prelude::*;
/// use epserde::ser::{self, WriteWithNames};
///
/// struct Name(Vec<u8>);
///
/// impl SerInner for Name {
///     type SerType = Self;
///     epserde::chain_constants!(Vec<u8>; no_utf8_scan = false);
///
///     fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         backend.write("0", &self.0)
///     }
/// }
///
/// assert!(<Name as SerInner>::NO_BIT_SCAN);
/// assert!(!<Name as SerInner>::NO_UTF8_SCAN);
/// ```
///
/// [`ZeroCopy::NO_PADDING_BYTES`]: crate::traits::ZeroCopy::NO_PADDING_BYTES
/// [`NO_PADDING`]: SerInner::NO_PADDING
/// [`NO_BIT_SCAN`]: SerInner::NO_BIT_SCAN
/// [`NO_UTF8_SCAN`]: SerInner::NO_UTF8_SCAN
/// [`ASSERTIONS`]: SerInner::ASSERTIONS
#[macro_export]
macro_rules! chain_constants {
    ($($ty:ty),* ; $($name:ident = $value:expr),+ $(,)?) => {
        $crate::__chain_constants!(
            [$($ty),*]
            { true $(&& $crate::__chain_option!(no_padding $name $value))+ }
            {}
            { true $(&& $crate::__chain_option!(no_bit_scan $name $value))+ }
            { true $(&& $crate::__chain_option!(no_utf8_scan $name $value))+ }
        );
    };
    ($($ty:ty),* $(,)?) => {
        $crate::__chain_constants!([$($ty),*] { true } {});
    };
}

/// Expands to the given value if the two given names of options of
/// [`chain_constants!`] are the same, and to `true` if they are different.
/// If the second name is not an option, it expands to a compile error for the
/// constant `no_padding`, so that the error is reported once.
#[doc(hidden)]
#[macro_export]
macro_rules! __chain_option {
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
    // An unknown option is reported once, when the first constant is defined
    (no_padding $option:ident $value:expr) => {
        ::core::compile_error!(::core::concat!(
            "unknown option `",
            ::core::stringify!($option),
            "` of chain_constants!: the options are `no_padding`, `no_bit_scan`, and `no_utf8_scan`"
        ))
    };
    ($constant:ident $option:ident $value:expr) => {
        true
    };
}

/// Defines the constants of [`SerInner`] chaining those of the given types,
/// as [`chain_constants!`] does, combining by conjunction the first given
/// expression with the constant [`SerInner::NO_PADDING`], appending the given
/// statements to the constant [`SerInner::ASSERTIONS`], and combining by
/// conjunction the given optional expressions with the constants
/// [`SerInner::NO_BIT_SCAN`] and [`SerInner::NO_UTF8_SCAN`]. Used by
/// [`chain_constants!`] and by the Epserde derive macro, which passes the
/// check of the layout of zero-copy types and the assertions of the attributes
/// on the instantiations of generic types.
#[doc(hidden)]
#[macro_export]
macro_rules! __chain_constants {
    ([$($ty:ty),*] { $no_padding:expr } { $($assertions:tt)* }) => {
        $crate::__chain_constants!(
            [$($ty),*] { $no_padding } { $($assertions)* } { true } { true }
        );
    };
    ([$($ty:ty),*] { $no_padding:expr } { $($assertions:tt)* }
        { $no_bit_scan:expr } { $no_utf8_scan:expr }) => {
        const NO_PADDING: bool =
            $no_padding $( && <$ty as $crate::ser::SerInner>::NO_PADDING )*;
        const NO_BIT_SCAN: bool =
            $no_bit_scan $( && <$ty as $crate::ser::SerInner>::NO_BIT_SCAN )*;
        const NO_UTF8_SCAN: bool =
            $no_utf8_scan $( && <$ty as $crate::ser::SerInner>::NO_UTF8_SCAN )*;
        const ASSERTIONS: () = {
            $( $crate::checked::__chain_assertions::<$ty>(); )*
            $($assertions)*
        };
    };
}

/// Asserts that a Boolean constant of [`SerInner`] is true for the given
/// types, and evaluates their assertions. The string literals are the text
/// before and after the name of the type in the error message.
#[doc(hidden)]
#[macro_export]
macro_rules! __assert_constant {
    ($constant:ident, $before:literal, $after:literal, $($ty:ty),+) => {
        $(
            const _: () = <$ty as $crate::ser::SerInner>::ASSERTIONS;
            const _: () = ::core::assert!(
                <$ty as $crate::ser::SerInner>::$constant,
                ::core::concat!($before, "`", ::core::stringify!($ty), "`", $after)
            );
        )+
    };
}

/// Asserts at compile time that the zero-copy types involved in the given
/// types have no padding (see [`SerInner::NO_PADDING`]), so that serialization
/// writes their values directly, without copying them.
///
/// The macro evaluates also the constant [`SerInner::ASSERTIONS`] of the types,
/// which checks the attributes of the types involved on their instantiations.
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
        $crate::__assert_constant!(
            NO_PADDING,
            "serialization of ",
            " copies zero-copy values to replace their padding with zeros",
            $($ty),+
        );
    };
}

/// Asserts at compile time that checked deserialization of the given types
/// does not validate the elements of sequences of zero-copy values (see
/// [`SerInner::NO_BIT_SCAN`]).
///
/// The macro evaluates also the constant [`SerInner::ASSERTIONS`] of the types,
/// which checks the attributes of the types involved on their instantiations.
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
        $crate::__assert_constant!(
            NO_BIT_SCAN,
            "checked deserialization of ",
            " validates the elements of a sequence of zero-copy values whose type has invalid bit patterns, in time linear in its length",
            $($ty),+
        );
    };
}

/// Asserts at compile time that checked deserialization of the given types
/// does not validate strings (see [`SerInner::NO_UTF8_SCAN`]).
///
/// The macro evaluates also the constant [`SerInner::ASSERTIONS`] of the types,
/// which checks the attributes of the types involved on their instantiations.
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
        $crate::__assert_constant!(
            NO_UTF8_SCAN,
            "checked deserialization of ",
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
/// A structure with padding can be used with the serialization methods,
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
/// let _ = [Padding { a: 0, b: 0 }].serialize(&mut <AlignedCursor>::new());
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
/// let _ = h.serialize(&mut <AlignedCursor>::new());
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
/// let _ = h.serialize(&mut <AlignedCursor>::new());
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
/// let _ = T::deserialize_full(&mut &[0_u8; 0][..]);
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
/// let _ = T::deserialize_full(&mut &[0_u8; 0][..]);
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
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[epserde(zero_copy)]
/// enum Kind { A, B }
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Outer { kind: Kind }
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
/// The instantiations of a generic type used with a serialization method or a
/// checked deserialization method are checked against the attributes, also
/// when nested in another type:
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
/// let _ = Outer::deserialize_full(&mut &[0_u8; 0][..]);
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
/// let _ = Outer::deserialize_full(&mut &[0_u8; 0][..]);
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
/// let _ = <Vec<Option<Holder<u8>>>>::deserialize_full(&mut &[0_u8; 0][..]);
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
/// let _ = <Vec<Option<Holder<bool>>>>::deserialize_full(&mut &[0_u8; 0][..]);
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
/// The checked methods loading or mapping data evaluate the assertions, and the
/// unchecked ones do not:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: T }
///
/// // SAFETY: there is no data
/// let _ = unsafe { <Holder<Vec<bool>>>::read_mem_unchecked(&mut &[][..], 0) };
/// let _ = <Holder<Vec<u8>>>::read_mem(&mut &[][..], 0);
/// #[cfg(feature = "mmap")]
/// {
///     let flags = Flags::empty();
///     // SAFETY: there is no data
///     let _ = unsafe { <Holder<Vec<bool>>>::read_mmap_unchecked(&mut &[][..], 0, flags) };
///     let _ = <Holder<Vec<u8>>>::read_mmap(&mut &[][..], 0, flags);
///     // SAFETY: the file does not exist
///     let _ = unsafe { <Holder<Vec<bool>>>::mmap_unchecked("", flags) };
///     // SAFETY: the file does not exist
///     let _ = unsafe { <Holder<Vec<u8>>>::mmap("", flags) };
/// }
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: T }
///
/// let _ = <Holder<Vec<bool>>>::read_mem(&mut &[][..], 0);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: T }
///
/// let _ = <Holder<Vec<bool>>>::read_mmap(&mut &[][..], 0, Flags::empty());
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(no_bit_scan)]
/// struct Holder<T> { v: T }
///
/// let _ = unsafe { <Holder<Vec<bool>>>::mmap("", Flags::empty()) };
/// ```
///
/// The methods loading data into memory require the constant
/// [`EPS_ALIGN_OF`] of a type to be a power of two:
///
/// ```
/// use epserde::prelude::*;
/// use epserde::traits::Deep;
/// use epserde::deser::{self, SliceWithPos};
/// use epserde::ser::{self, WriteWithNames};
///
/// struct HandWritten;
///
/// impl CopyType for HandWritten {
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
///     epserde::chain_constants!();
///     fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         Ok(())
///     }
/// }
/// impl Deser for HandWritten {
///     type Type<'a> = Self;
///     epserde::check_covariance!();
/// }
/// impl DeserEpsInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 128;
///     fn _deser_eps_inner<'a, const CHECKED: bool>(_backend: &mut SliceWithPos<'a, CHECKED>) -> deser::Result<Self> {
///         Ok(Self)
///     }
/// }
///
/// let _ = HandWritten::read_mem(&mut &[][..], 0);
/// ```
///
/// ```compile_fail
/// use epserde::prelude::*;
/// use epserde::traits::Deep;
/// use epserde::deser::{self, SliceWithPos};
/// use epserde::ser::{self, WriteWithNames};
///
/// struct HandWritten;
///
/// impl CopyType for HandWritten {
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
///     epserde::chain_constants!();
///     fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         Ok(())
///     }
/// }
/// impl Deser for HandWritten {
///     type Type<'a> = Self;
///     epserde::check_covariance!();
/// }
/// impl DeserEpsInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 100;
///     fn _deser_eps_inner<'a, const CHECKED: bool>(_backend: &mut SliceWithPos<'a, CHECKED>) -> deser::Result<Self> {
///         Ok(Self)
///     }
/// }
///
/// let _ = HandWritten::read_mem(&mut &[][..], 0);
/// ```
///
/// The constants `ZeroCopy::NO_PADDING_BYTES` and `SerInner::NO_PADDING` of a
/// zero-copy type must be equal:
///
/// ```
/// use core::mem::MaybeUninit;
/// use epserde::prelude::*;
/// use epserde::traits::Zero;
/// use epserde::deser::{self, SliceWithPos};
/// use epserde::deser::helpers::{deser_eps_zero, deser_full_zero};
/// use epserde::ser::{self, WriteWithNames};
/// use epserde::ser::helpers::ser_zero;
///
/// #[derive(Clone, Copy)]
/// #[repr(C)]
/// struct HandWritten(u32);
///
/// impl CopyType for HandWritten {
///     type Copy = Zero;
/// }
/// // SAFETY: the type is repr(C), and its only field is an integer
/// unsafe impl ZeroCopy for HandWritten {
///     const ANY_BITS: bool = true;
///     fn is_valid_bits(_bytes: &[u8]) -> bool {
///         true
///     }
///     const NO_PADDING_BYTES: bool = true;
///     fn clear_padding_bytes(&self, _bytes: &mut [MaybeUninit<u8>]) {}
/// }
/// impl TypeHash for HandWritten {
///     fn type_hash(_hasher: &mut impl core::hash::Hasher) {}
/// }
/// impl AlignHash for HandWritten {
///     fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
/// }
/// impl PadTo for HandWritten {
///     const PAD_TO: usize = 4;
/// }
/// impl SerInner for HandWritten {
///     type SerType = Self;
///     const IS_ZERO_COPY: bool = true;
///     epserde::chain_constants!(; no_padding = true);
///     fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         ser_zero(backend, self)
///     }
/// }
/// impl Deser for HandWritten {
///     type Type<'a> = &'a Self;
///     epserde::check_covariance!();
/// }
/// impl DeserFullInner for HandWritten {
///     fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
///         deser_full_zero::<Self, _>(backend)
///     }
/// }
/// impl DeserEpsInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 4;
///     fn _deser_eps_inner<'a, const CHECKED: bool>(
///         backend: &mut SliceWithPos<'a, CHECKED>,
///     ) -> deser::Result<&'a Self> {
///         deser_eps_zero(backend)
///     }
/// }
///
/// let _ = HandWritten(0).serialize(&mut <AlignedCursor>::new());
/// ```
///
/// ```compile_fail
/// use core::mem::MaybeUninit;
/// use epserde::prelude::*;
/// use epserde::traits::Zero;
/// use epserde::deser::{self, SliceWithPos};
/// use epserde::deser::helpers::{deser_eps_zero, deser_full_zero};
/// use epserde::ser::{self, WriteWithNames};
/// use epserde::ser::helpers::ser_zero;
///
/// #[derive(Clone, Copy)]
/// #[repr(C)]
/// struct HandWritten(u32);
///
/// impl CopyType for HandWritten {
///     type Copy = Zero;
/// }
/// // SAFETY: the type is repr(C), and its only field is an integer
/// unsafe impl ZeroCopy for HandWritten {
///     const ANY_BITS: bool = true;
///     fn is_valid_bits(_bytes: &[u8]) -> bool {
///         true
///     }
///     const NO_PADDING_BYTES: bool = true;
///     fn clear_padding_bytes(&self, _bytes: &mut [MaybeUninit<u8>]) {}
/// }
/// impl TypeHash for HandWritten {
///     fn type_hash(_hasher: &mut impl core::hash::Hasher) {}
/// }
/// impl AlignHash for HandWritten {
///     fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
/// }
/// impl PadTo for HandWritten {
///     const PAD_TO: usize = 4;
/// }
/// impl SerInner for HandWritten {
///     type SerType = Self;
///     const IS_ZERO_COPY: bool = true;
///     epserde::chain_constants!(; no_padding = false);
///     fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
///         ser_zero(backend, self)
///     }
/// }
/// impl Deser for HandWritten {
///     type Type<'a> = &'a Self;
///     epserde::check_covariance!();
/// }
/// impl DeserFullInner for HandWritten {
///     fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
///         deser_full_zero::<Self, _>(backend)
///     }
/// }
/// impl DeserEpsInner for HandWritten {
///     const EPS_ALIGN_OF: usize = 4;
///     fn _deser_eps_inner<'a, const CHECKED: bool>(
///         backend: &mut SliceWithPos<'a, CHECKED>,
///     ) -> deser::Result<&'a Self> {
///         deser_eps_zero(backend)
///     }
/// }
///
/// let _ = HandWritten(0).serialize(&mut <AlignedCursor>::new());
/// ```
///
/// A type whose fields are all zero-copy must be declared as zero-copy or
/// deep-copy:
///
/// ```
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// #[epserde(deep_copy)]
/// struct Pair { a: u64, b: [u32; 2] }
///
/// let _ = Pair { a: 0, b: [1, 2] }.serialize(&mut <AlignedCursor>::new());
/// ```
///
/// ```compile_fail,E0080
/// use epserde::prelude::*;
///
/// #[derive(Epserde)]
/// struct Pair { a: u64, b: [u32; 2] }
///
/// let _ = Pair { a: 0, b: [1, 2] }.serialize(&mut <AlignedCursor>::new());
/// ```
///
/// [`assert_no_padding!`]: crate::assert_no_padding
/// [`assert_no_bit_scan!`]: crate::assert_no_bit_scan
/// [`assert_no_utf8_scan!`]: crate::assert_no_utf8_scan
/// [`EPS_ALIGN_OF`]: crate::deser::DeserEpsInner::EPS_ALIGN_OF
#[cfg(all(doctest, feature = "derive", feature = "std"))]
pub struct CompileChecks;
