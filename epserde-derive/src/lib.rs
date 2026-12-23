/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![allow(clippy::collapsible_if)]

//! Derive procedural macros for the [`epserde`] crate.
//!
//! The macro [`Epserde`] makes a type serializable and deserializable, and
//! supports a number of [attributes]; the macro [`TypeInfo`] generates only
//! part of the implementation.
//!
//! [`epserde`]: https://docs.rs/epserde/latest/epserde/
//! [attributes]: macro@Epserde#attributes

mod attrs;
mod epserde;
mod type_info;
mod utils;

/// Generates an [ε-serde] implementation for custom types.
///
/// It generates implementations for the traits [`CopyType`], [`TypeHash`],
/// [`AlignHash`], [`SerInner`], [`Deser`], [`DeserFullInner`], and
/// [`DeserEpsInner`] (and [`ZeroCopy`] and [`PadTo`] for zero-copy types).
/// The methods of [`Serialize`] are then available for the type, and those of
/// [`DeserializeFull`] and [`DeserializeEps`] according to the [kinds of
/// deserialization] it supports.
///
/// Presently we do not support unions.
///
/// The [bounds] of the type parameters, written in the list of the parameters
/// or in a where clause, are required also of their (de)serialization types.
///
/// # Attributes
///
/// The generated implementation can be controlled by a number of attributes.
/// The following ones apply to a type, and can be combined, as in
/// `#[epserde(zero_copy, no_padding)]`:
///
/// - `#[epserde(zero_copy)]` and `#[epserde(deep_copy)]` declare that the type
///   is [zero-copy or deep-copy];
///
/// - `#[epserde(no_padding)]`, `#[epserde(no_bit_scan)]`, and
///   `#[epserde(no_utf8_scan)]` [assert properties of the type] at compile
///   time;
///
/// - `#[epserde(full_copy(T, ...))]` declares that the listed type parameters
///   are [full-copy];
///
/// - `#[epserde(phantom(T, ...))]` declares that the listed type parameters are
///   [phantom] throughout the type;
///
/// - `#[epserde(deser(full))]` and `#[epserde(deser(eps))]` select the [kind of
///   deserialization] that the macro implements;
///
/// - `#[epserde(bound(ser = "...", deser = "..."))]` adds [trait bounds] to the
///   generated implementations.
///
/// Several `deser(...)` attributes accumulate their kinds.
///
/// There is also an attribute that applies to a field:
///
/// - `#[epserde(force_full_copy)]` forces [full-copy deserialization of the
///   field].
///
/// Attributes cannot be applied to the variants of an enum.
///
/// # Zero-copy and deep-copy types
///
/// The attribute `#[epserde(zero_copy)]` generates an implementation for a
/// zero-copy type: the type must be `repr(C)`, it must implement [`Copy`], and
/// the types of all its fields must be zero-copy. See the documentation of
/// [`ZeroCopy`] for more details.
///
/// These conditions are checked at compile time, so the attribute can be used in
/// safe code. An attribute macro modifying the type must precede the derive
/// macro, which generates its code from the declaration that it receives.
///
/// Without this attribute, the type is deep-copy. However, if the types of all
/// fields are zero-copy and the type has no lifetime parameters, a compile-time
/// error (a `const` assertion in the generated `_ser_inner`) will be raised
/// when you serialize an instance of the type, unless you add the explicit
/// attribute `#[epserde(deep_copy)]`. The two attributes cannot be used
/// together.
///
/// A type parameter `T` occurring as the element type of a vector, a boxed
/// slice, or an array in an ε-copy field (e.g., `Vec<T>`) must be bounded by
/// [`DeepCopy`]: if `T` were zero-copy, ε-copy deserialization would replace
/// the sequence with a reference to a slice, which cannot be expressed by
/// replacing `T`. Without the bound, the error states that the parameter must
/// be deep-copy.
///
/// # Type hash
///
/// The header of serialized data contains a hash of the definition of the
/// serialization type, and deserialization returns the error
/// [`TypeHashMismatch`] if it differs from that of the deserializing type. The
/// hash of a type deriving `Epserde` depends on the path of the module
/// containing the type and on its name, and on the names and the types of its
/// fields (and, for an enum, on the names of its variants), in the order of
/// their declaration: moving the type to another module, renaming the type, a
/// field, or the crate containing the type, or reordering the fields or the
/// variants makes the data serialized before unreadable.
///
/// The hash depends also on whether the type is zero-copy or deep-copy, on the
/// names, types, and values of its const parameters, and, for zero-copy enums,
/// on the discriminants of the variants.
///
/// The header contains also an alignment hash, which depends on the layout of
/// zero-copy data (sizes, alignments, and padding) and on the `repr` attributes
/// of zero-copy types: if it differs, deserialization returns the error
/// [`AlignHashMismatch`].
///
/// # ε-copy and full-copy fields
///
/// Each field of a deep-copy type is either _ε-copy_ or _full-copy_. By
/// default, a field is ε-copy if its type mentions a [lifetime parameter], or a
/// type parameter by itself, that is, not only inside a projection such as
/// `T::Assoc`, a reference, or `PhantomData<…>`; all other fields are
/// full-copy, as there is nothing to replace in their types. ε-copy
/// deserialization deserializes the ε-copy fields by ε-copy, and reads the
/// full-copy fields in full, as full-copy deserialization does.
///
/// Type parameters are classified in the same way: a parameter is _ε-copy_ if
/// it occurs by itself in an ε-copy field, and _full-copy_ if it occurs by
/// itself in a full-copy field, or inside a reference: a reference in the
/// deserialization type points to values of the original type in the serialized
/// data (e.g., `T` is full-copy in a field of type `&'a [T]`, even if the field
/// is ε-copy). In `Deser::Type<'a>` an ε-copy parameter `T` is
/// replaced with `<T as Deser>::Type<'a>`, and a lifetime parameter mentioned
/// in an ε-copy field with `'a`, whereas the types of the full-copy fields are
/// the same. A parameter can thus be both ε-copy and full-copy only if it is
/// its own deserialization type, which requires the bound
/// `T: for<'a> Deser<Type<'a> = T>`. If one of the occurrences is inside a
/// reference, use instead one of the two attributes below.
///
/// Two attributes change the default: the field attribute [`force_full_copy`]
/// makes a field full-copy, and the type attribute [`full_copy(...)`] declares
/// that a type parameter is full-copy, so that it is not ε-copy, and a field
/// whose type parameters are all listed, and whose type mentions no lifetime
/// parameter, is full-copy.
///
/// # Kinds of deserialization
///
/// A deep-copy type supports each kind of deserialization that its fields
/// support, as each generated implementation has its own bounds:
///
/// - [`DeserFullInner`] requires that the type of every field implements
///   [`DeserFullInner`];
///
/// - [`Deser`] requires that every ε-copy parameter implements
///   [`Deser`];
///
/// - [`DeserEpsInner`] requires that every ε-copy parameter implements
///   [`DeserEpsInner`], and that the type of every full-copy field implements
///   [`DeserFullInner`], as both kinds of deserialization read full-copy
///   fields in full; for the same reason, a parameter listed in
///   `#[epserde(full_copy(...))]` that occurs in an ε-copy field must implement
///   [`DeserFullInner`].
///
/// For example, given
///
/// ```ignore
/// #[derive(Epserde)]
/// struct Pair<T> {
///     data: T,
///     len: usize,
/// }
/// ```
///
/// the type `Pair<Vec<u64>>` supports both kinds of deserialization, and the
/// methods of [`DeserializeFull`] and [`DeserializeEps`] are available for it;
/// if `S` supports ε-copy deserialization only, `Pair<S>` supports ε-copy
/// deserialization only, and just the methods of [`DeserializeEps`] are
/// available for it. The type of a full-copy field (e.g., a field whose type
/// mentions no type or lifetime parameter) must support full-copy
/// deserialization.
///
/// # The `deser(...)` type-level attribute
///
/// A type-level attribute that selects the kinds of deserialization that the
/// macro implements. It takes a comma-separated list of kinds, `full` and
/// `eps`; `#[epserde(deser(full, eps))]` is the default.
///
/// With `#[epserde(deser(full))]` the macro implements [`DeserFullInner`]
/// only. The type has no deserialization type, so nothing that concerns
/// ε-copy deserialization applies to it: for example, the type parameter of a
/// field of type `Vec<A>` can be zero-copy. For the same reason, the
/// attributes `#[epserde(force_full_copy)]`, `#[epserde(full_copy(...))]`, and
/// `#[epserde(bound(deser = "..."))]` are rejected.
///
/// ```ignore
/// #[derive(Epserde)]
/// #[epserde(deser(full))]
/// struct Loaded<A: ZeroCopy> {
///     payload: Vec<A>,
/// }
/// ```
///
/// With `#[epserde(deser(eps))]` the macro implements [`Deser`] and
/// [`DeserEpsInner`] only, so a type meant to be mapped into memory cannot be
/// loaded by copy by mistake. Such a type can occur in a field of another type
/// deriving `Epserde` only if the field is ε-copy (e.g., a field of type `T`
/// instantiated with it), and then the latter type supports ε-copy
/// deserialization only, too.
///
/// The attribute is rejected on zero-copy types, which support both kinds of
/// deserialization.
///
/// # Lifetime parameters
///
/// A field whose type mentions a lifetime parameter of the type is ε-copy, and
/// in `Deser::Type<'a>` every lifetime parameter occurring in an ε-copy field
/// is replaced by `'a`. The type of such a field can be
///
/// - a reference to a slice of zero-copy values;
/// - a reference to a string;
/// - a reference to a zero-copy value, except for primitive types, nonzero
///   integers, and zero-sized standard types;
/// - a type with lifetime parameters deriving `Epserde`;
/// - a standard type containing these types (e.g., `Option<&'a [u8]>`),
///
/// as the deserialization type of these types is the type itself with its
/// lifetime replaced:
///
/// ```ignore
/// #[derive(Epserde)]
/// struct View<'a> {
///     data: &'a [u8],  // &'b [u8] in Deser::Type<'b>
///     name: &'a str,   // &'b str in Deser::Type<'b>
///     len: usize,      // full-copy
/// }
/// ```
///
/// A reference supports ε-copy deserialization only, and so does `View`: the
/// bound `&'a [u8]: DeserFullInner` of the generated implementation of
/// [`DeserFullInner`] never holds. The lifetime of a reference must be a
/// parameter of the type, as the type of a field without parameters is not
/// modified in the deserialization type.
///
/// A type parameter inside a reference is [full-copy][Full-copy parameters]. If
/// it is also the type of another field, list it in [`full_copy(...)`]:
///
/// ```ignore
/// #[derive(Epserde)]
/// #[epserde(full_copy(T))]
/// struct Slice<'a, T: ZeroCopy> {
///     data: &'a [T],  // &'b [T] in Deser::Type<'b>
///     default: T,     // full-copy
/// }
/// ```
///
/// The same attribute is necessary on a type with a field of type
/// `Slice<'a, T>`.
///
/// The deserialization type must be covariant in its lifetime, so the type
/// must be covariant in the lifetime parameters that are replaced; the
/// compiler checks it, except for lifetimes occurring only in `PhantomData`
/// fields of types with ε-copy type parameters. A lifetime parameter that is
/// replaced cannot occur in a field marked with `#[epserde(force_full_copy)]`,
/// whose type is preserved verbatim. Zero-copy types have no lifetime
/// parameters, as they contain no references.
///
/// # Checked deserialization
///
/// The methods of [`Serialize`] and the safe [checked methods] of
/// [`DeserializeFull`] and [`DeserializeEps`] are available for the type: no
/// annotation is necessary. For zero-copy types, the macro implements the
/// validation of bit patterns used by checked deserialization (the items
/// `ANY_BITS` and `is_valid_bits` of [`ZeroCopy`]): the fields of
/// structures are validated, and the tags of enums, followed by the fields of
/// the corresponding variant. Analogously, the macro implements the
/// replacement of padding bytes with zeros used by serialization (the items
/// `NO_PADDING_BYTES` and `clear_padding_bytes` of [`ZeroCopy`]).
///
/// Three attributes assert properties of the type at compile time:
///
/// - `#[epserde(no_padding)]`: the type has no padding, and neither have the
///   zero-copy types it contains, so serialization does not need to copy their
///   values;
///
/// - `#[epserde(no_bit_scan)]`: checked deserialization of the type does not
///   validate, in time linear in their length, the elements of vectors, boxed
///   slices, or slices of zero-copy values;
///
/// - `#[epserde(no_utf8_scan)]`: checked deserialization of the type does not
///   validate strings.
///
/// If an assertion does not hold, the compiler reports an error pointing at the
/// offending field. See the [assertions section] of the documentation of the
/// module `checked` for the details, including the meaning of the attributes on
/// zero-copy types and on generic types.
///
/// # Bounds
///
/// The serialization type and the deserialization type of a derived type are
/// instances of the same type, with other type arguments: for example, the
/// serialization type of `S<Vec<u8>>` is `S<Box<[u8]>>`, and its
/// deserialization type is `S<&[u8]>`. The bounds of the type, written in the
/// list of the parameters or in a where clause, must thus hold for the new
/// arguments, too, and the generated implementations require it. Given
///
/// ```ignore
/// #[derive(Epserde)]
/// struct S<T: AsRef<[U]>, U> {
///     t: T,
///     u: U,
/// }
/// ```
///
/// `S<T, U>` can be serialized if `SerType<T>: AsRef<[SerType<U>]>`, and it has
/// a deserialization type if `DeserType<'a, T>: AsRef<[DeserType<'a, U>]>` for
/// every `'a`. Both hold for `S<Vec<u8>, u8>`, which is ε-copy deserialized as
/// `S<&[u8], u8>`. [Full-copy parameters] are not replaced in the
/// deserialization type, so they are left as they are in the second
/// requirement.
///
/// In particular, if the bound is on a trait of yours, implementing the trait
/// for `Vec<u8>` is not sufficient to use `S<Vec<u8>>`: serialization and
/// deserialization require an implementation for `Box<[u8]>`, and ε-copy
/// deserialization requires also one for `&[u8]`. The implementation for
/// `Box<[u8]>` makes it possible to deserialize the same data as an
/// `S<Box<[u8]>>`, too.
///
/// Three rules complete the picture:
///
/// - An associated type of a parameter must be written with its trait, as in
///   `<T as Trait>::Assoc`, for the parameter to be replaced in it. The macro
///   does not know the trait of `T::Assoc`, which is left as it is.
///
/// - A bound that sets an associated type to a type mentioning an [ε-copy
///   parameter] (e.g., `T: IntoIterator<Item = U>`, or `F: Fn(U) -> U`, where
///   the associated type is the return type) is not required of the
///   deserialization types, as Rust cannot state such a requirement for all
///   their lifetimes. The compiler must then be able to prove it from the
///   other bounds, which happens when each parameter occurring in the bound
///   - is [full-copy][Full-copy parameters], so it is not replaced, or
///   - is its own deserialization type, that is, it has the bound `T: for<'a>
///     Deser<Type<'a> = T>`.
///
///   Otherwise, the compiler reports that the bound does not hold for the
///   deserialization types.
///
/// - A bound that is necessary only to the methods of the type belongs to
///   their `impl` blocks, where it has no effect on the generated
///   implementations.
///
/// To add a predicate to the generated implementations only, without replacing
/// anything in it, use the attribute [`bound(...)`].
///
/// # The `bound(...)` type-level attribute
///
/// You can specify additional where-clause bounds for the generated
/// (de)serialization implementations using `#[epserde(bound(deser = "...", ser
/// = "..."))]`. This is useful when a field type involves an associated type
/// of an ε-copy type parameter, as the associated type must be the same after
/// the replacement. The predicates are added verbatim: those of `ser` to the
/// implementation of [`SerInner`], and those of `deser`, which concern
/// deserialization types, to the implementations of [`Deser`] and
/// [`DeserEpsInner`]. The attribute is rejected on zero-copy
/// types, as they perform no substitution: write the bounds in the declaration
/// of the type. For example:
///
/// ```ignore
/// #[derive(Epserde)]
/// #[epserde(bound(
///     deser = "for<'a> <B as Deser>::Type<'a>: WordType<Word = B::Word>"
/// ))]
/// pub struct BitFieldVec<B: WordType = Vec<usize>> {
///     bits: B,
///     mask: B::Word,
/// }
/// ```
///
/// # The `force_full_copy` field attribute
///
/// A field-level marker (no arguments) that pins a field to full-copy
/// deserialization and keeps its type verbatim in `Deser::Type<'a>`.
///
/// `#[epserde(force_full_copy)]` opts a single [ε-copy field] out of the
/// default:
///
/// - the field is full-copy deserialized;
/// - its type is preserved verbatim in `Deser::Type<'a>`;
/// - its occurrences of type parameters do not contribute to the ε-copy
///   parameters.
///
/// Typical uses are a field whose content must be owned also after ε-copy
/// deserialization (e.g., a `Vec<T>` that must not become a reference to a
/// slice), and a field whose type does not support the replacement of its type
/// parameters in the deserialization type.
///
/// The marker takes no arguments and affects only deserialization. It is
/// rejected if it appears anywhere inside a type marked
/// `#[epserde(zero_copy)]`: zero-copy types are read as raw bytes, so the
/// marker has no meaning there. It is rejected also on a field that is
/// full-copy without it, as it would have no effect: this happens when the type
/// of the field contains no lifetime parameter, and no type parameter by itself
/// besides those listed in `full_copy(...)` or `phantom(...)`.
///
/// Example:
///
/// ```ignore
/// #[derive(Epserde)]
/// struct Outer<T> {
///     #[epserde(force_full_copy)]
///     data: Vec<T>,  // stays as Vec<T> in Deser::Type<'a>, full-copy
/// }
/// ```
///
/// # The `full_copy(...)` type-level attribute
///
/// A type-level attribute that pins one or more type parameters to
/// full-copy deserialization. It takes a comma-separated list of type
/// parameters of the item: `#[epserde(full_copy(T, U))]`.
///
/// The derive classifies a parameter as ε-copy whenever it occurs in an ε-copy
/// field, assuming that the type of the field replaces the parameter in its own
/// deserialization type. A nested type might instead hold the parameter in a
/// full-copy field of its own: then, the deserialization type of the field
/// keeps the parameter, and the generated code does not compile.
///
/// `full_copy(T)` declares that `T` is full-copy in such a case: `T` is kept
/// verbatim in `Deser::Type<'a>`, and a field whose type parameters are all
/// listed, and whose type mentions no lifetime parameter, is full-copy. It
/// affects only the deserialization type; the serialization type
/// (`SerInner::SerType`) is unaffected.
///
/// It is rejected on a `#[epserde(zero_copy)]` type (whose `Deser::Type<'a>` is
/// `&'a Self`, substituting nothing), on a const parameter, and on an
/// identifier that is not a declared type parameter. Listing a parameter that
/// is already full-copy (or that does not occur in any field) has no effect.
///
/// Example: `Inner` holds `T` in a field marked `force_full_copy`, so `T` is
/// full-copy in `Outer`, too:
///
/// ```ignore
/// #[derive(Epserde)]
/// struct Inner<T> {
///     #[epserde(force_full_copy)]
///     x: T,
/// }
///
/// #[derive(Epserde)]
/// #[epserde(full_copy(T))]
/// struct Outer<T> {
///     inner: Inner<T>,  // the deserialization type of Inner<T> is Inner<T>
/// }
/// ```
///
/// # The `phantom(...)` type-level attribute
///
/// A type-level attribute that declares one or more type parameters phantom
/// throughout the type. It takes a comma-separated list of type parameters of
/// the item: `#[epserde(phantom(T, U))]`.
///
/// List a parameter only if in the field types it occurs only inside
/// `PhantomData`, possibly nested in other types, as in the example below: the
/// derive cannot check this condition. Listed parameters are ignored when
/// classifying fields, so a field is ε-copy only if its type contains also a
/// lifetime parameter or another type parameter that makes it so. They are never
/// substituted, neither in the serialization type nor in `Deser::Type<'a>`, and
/// no bounds on the (de)serialization traits are emitted for them, so they can
/// be instantiated with non-serializable types such as `str`.
///
/// It shares the rejections of `full_copy(...)`: it is rejected on a
/// `#[epserde(zero_copy)]` type, on a const parameter, and on an identifier
/// that is not a declared type parameter. Moreover, a parameter cannot be
/// listed both in `phantom(...)` and in `full_copy(...)`.
///
/// Example: `T` occurs only inside `PhantomData`, so it can be declared
/// phantom and instantiated with `str`:
///
/// ```ignore
/// // Here the derive code can establish locally that T is inside a PhantomData
/// #[derive(Epserde)]
/// struct HiddenPhantom<T: ?Sized> {
///     marker: PhantomData<T>,
/// }
///
/// // Here we need the attribute
/// #[derive(Epserde)]
/// #[epserde(phantom(T))]
/// struct Data<T: ?Sized, U> {
///     data: U,
///     hidden: HiddenPhantom<T>,
/// }
/// ```
///
/// [ε-serde]: https://docs.rs/epserde/latest/epserde/
/// [zero-copy or deep-copy]: #zero-copy-and-deep-copy-types
/// [assert properties of the type]: #checked-deserialization
/// [full-copy]: #the-full_copy-type-level-attribute
/// [phantom]: #the-phantom-type-level-attribute
/// [trait bounds]: #the-bound-type-level-attribute
/// [`bound(...)`]: #the-bound-type-level-attribute
/// [bounds]: #bounds
/// [Full-copy parameters]: #ε-copy-and-full-copy-fields
/// [ε-copy parameter]: #ε-copy-and-full-copy-fields
/// [ε-copy field]: #ε-copy-and-full-copy-fields
/// [`full_copy(...)`]: #the-full_copy-type-level-attribute
/// [full-copy deserialization of the field]: #the-force_full_copy-field-attribute
/// [lifetime parameter]: #lifetime-parameters
/// [kind of deserialization]: #the-deser-type-level-attribute
/// [`TypeHashMismatch`]: https://docs.rs/epserde/latest/epserde/deser/enum.Error.html#variant.TypeHashMismatch
/// [`AlignHashMismatch`]: https://docs.rs/epserde/latest/epserde/deser/enum.Error.html#variant.AlignHashMismatch
/// [`DeepCopy`]: https://docs.rs/epserde/latest/epserde/traits/trait.DeepCopy.html
/// [`CopyType`]: https://docs.rs/epserde/latest/epserde/traits/trait.CopyType.html
/// [`Copy`]: https://doc.rust-lang.org/core/marker/trait.Copy.html
/// [`ZeroCopy`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html
/// [`TypeHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.TypeHash.html
/// [`AlignHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.AlignHash.html
/// [`PadTo`]: https://docs.rs/epserde/latest/epserde/traits/trait.PadTo.html
/// [`SerInner`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html
/// [`Deser`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html
/// [`DeserFullInner`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserFullInner.html
/// [`DeserEpsInner`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserEpsInner.html
/// [`DeserializeFull`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html
/// [`DeserializeEps`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html
/// [`Serialize`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html
/// [kinds of deserialization]: #kinds-of-deserialization
/// [`force_full_copy`]: #the-force_full_copy-field-attribute
/// [checked methods]: https://docs.rs/epserde/latest/epserde/checked/index.html
/// [assertions section]: https://docs.rs/epserde/latest/epserde/checked/index.html#assertions
#[proc_macro_derive(Epserde, attributes(epserde))]
pub fn epserde_derive(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand(input, epserde::derive)
}

/// Generates a partial [ε-serde] implementation for custom types.
///
/// It generates implementations just for the traits [`TypeHash`] and
/// [`AlignHash`] (plus [`PadTo`] for zero-copy types), but not for
/// [`CopyType`], [`ZeroCopy`], [`SerInner`], or the deserialization traits: it
/// is meant for types whose other traits are implemented by hand, so that the
/// hashes need not be written by hand, too.
///
/// The only [attributes] supported are `#[epserde(zero_copy)]` and
/// `#[epserde(deep_copy)]`. See the documentation of [`Epserde`] for more
/// information.
///
/// [ε-serde]: https://docs.rs/epserde/latest/epserde/
/// [attributes]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`CopyType`]: https://docs.rs/epserde/latest/epserde/traits/trait.CopyType.html
/// [`ZeroCopy`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html
/// [`TypeHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.TypeHash.html
/// [`AlignHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.AlignHash.html
/// [`PadTo`]: https://docs.rs/epserde/latest/epserde/traits/trait.PadTo.html
/// [`SerInner`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html
#[proc_macro_derive(TypeInfo, attributes(epserde))]
pub fn type_info_derive(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand(input, type_info::derive)
}

/// Runs the implementation of a derive macro, converting errors into
/// compilation errors.
fn expand(
    input: proc_macro::TokenStream,
    derive: fn(syn::DeriveInput) -> syn::Result<proc_macro2::TokenStream>,
) -> proc_macro::TokenStream {
    syn::parse(input)
        .and_then(derive)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
