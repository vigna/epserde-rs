/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementation of the [`TypeInfo`] derive macro.
//!
//! [`TypeInfo`]: derive@crate::TypeInfo

pub(crate) mod enums;
pub(crate) mod structs;

use quote::quote;
use syn::{Data, DeriveInput, ImplGenerics, TypeGenerics, WhereClause};

use crate::attrs::{parse_epserde_attrs, reject_epserde_attrs, repr_hints};
use crate::utils::{check_zero_copy_lifetimes, get_type_const_params};
use enums::gen_enum_type_info_impl;
use structs::gen_struct_type_info_impl;

/// Context structure for the [`TypeInfo`] derive macro.
///
/// [`TypeInfo`]: derive@crate::TypeInfo
pub(crate) struct TypeInfoContext<'a> {
    /// The name of the type
    pub(crate) name: &'a syn::Ident,
    /// Const parameters, in order of appearance. Both the identifier and the
    /// type are hashed by the `TypeHash` implementation.
    pub(crate) const_params: Vec<&'a syn::ConstParam>,
    /// Generics for the `impl` clause as returned by [`split_for_impl`].
    ///
    /// [`split_for_impl`]: syn::Generics::split_for_impl
    pub(crate) generics_for_impl: ImplGenerics<'a>,
    /// Generics for the type as returned by [`split_for_impl`].
    ///
    /// [`split_for_impl`]: syn::Generics::split_for_impl
    pub(crate) generics_for_type: TypeGenerics<'a>,
    /// The where clause for the type being derived.
    pub(crate) where_clause: &'a WhereClause,
    /// Whether the type is zero-copy
    pub(crate) is_zero_copy: bool,
    /// `repr` attributes
    pub(crate) repr_attrs: Vec<String>,
}

impl TypeInfoContext<'_> {
    /// Returns the type that is hashed for a field of the given type.
    ///
    /// For deep-copy types it is the serialization type. In zero-copy types the
    /// serialization type of every field is the field type itself, so we hash
    /// the bare type: this matches the where clauses, which bound the bare
    /// field types, and keeps `TypeInfo` usable on generic zero-copy types
    /// whose parameters implement just the type-information traits, not
    /// `SerInner`.
    pub(crate) fn hashed_type(&self, field_type: &syn::Type) -> proc_macro2::TokenStream {
        if self.is_zero_copy {
            quote! { #field_type }
        } else {
            quote! { ::epserde::ser::SerType<#field_type> }
        }
    }

    /// Generates the code computing the alignment hash of a field of the given
    /// type.
    ///
    /// In zero-copy types fields are contiguous in memory, so the offset
    /// accumulates; in deep-copy types each field is realigned in the stream,
    /// so each starts at offset zero.
    pub(crate) fn gen_field_align_hash(&self, field_type: &syn::Type) -> proc_macro2::TokenStream {
        let hashed_type = self.hashed_type(field_type);
        let offset_of = if self.is_zero_copy {
            quote! { offset_of }
        } else {
            quote! { &mut 0 }
        };
        quote! {
            <#hashed_type as ::epserde::traits::AlignHash>::align_hash(hasher, #offset_of);
        }
    }
}

/// Generates the `TypeHash` implementation body.
fn gen_type_hash_body(
    ctx: &TypeInfoContext,
    field_hashes: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    let copy_type = if ctx.is_zero_copy {
        "ZeroCopy"
    } else {
        "DeepCopy"
    };
    let name = &ctx.name;
    let const_idents = ctx
        .const_params
        .iter()
        .map(|c| &c.ident)
        .collect::<Vec<_>>();
    let const_types = ctx.const_params.iter().map(|c| &c.ty).collect::<Vec<_>>();

    quote! {
        use ::epserde::traits::TypeHash;

        // Hash in copy type
        ::epserde::traits::hash_str(hasher, #copy_type);

        // Hash in the name, type, and value of each const parameter. The type
        // is hashed so that parameters differing only in type (for instance
        // const N: u8 versus const N: u32) do not collide. The value is
        // preceded by the size of its type, which length-delimits it: values
        // are written in native endianness with no intrinsic length, so
        // without a delimiter the concatenated values of several parameters
        // would form an ambiguous byte stream.
        #(
            ::epserde::traits::hash_str(hasher, ::core::stringify!(#const_idents));
            <#const_types as TypeHash>::type_hash(hasher);
            ::epserde::traits::hash_usize(hasher, ::core::mem::size_of::<#const_types>());
            ::epserde::traits::ConstParamHash::const_param_hash(&#const_idents, hasher);
        )*

        // Hash in the fully qualified type name (module path + name),
        // so that two types with the same short name in different modules
        // do not collide.
        ::epserde::traits::hash_str(hasher, ::core::module_path!());
        ::epserde::traits::hash_str(hasher, ::core::stringify!(#name));

        // Hash in the names and the types of the fields
        #(
            #field_hashes
        )*
    }
}

/// Generates the `AlignHash` implementation body.
///
/// Each element of `align_hashes` contains the code for a group of fields that
/// are one after the other: there is one group for a structure, and one for
/// each variant for an enum.
fn gen_align_hash_body(
    ctx: &TypeInfoContext,
    align_hashes: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    if !ctx.is_zero_copy {
        // Each field is hashed with a fresh offset
        return quote! { #(#align_hashes)* };
    }
    let repr_attrs = &ctx.repr_attrs;
    // Note that for enums with fields this does not mirror the repr(C) layout
    // (tag, then a union of the variants at the first offset after the tag that
    // is a multiple of the largest field alignment): the tag is not hashed, and
    // variants are walked from the enum offset. Nothing is lost, though, as
    // size_of::<Self>() is hashed: equal walks put the fields at the same
    // offsets within their variant, and the size (union offset plus union size,
    // both monotone in the union alignment) is equal only if the union offsets
    // are equal. Mirroring the layout would just change the hash of every
    // zero-copy enum with fields.
    quote! {
        // Hash in the size: the padding is given by PadTo, so the size
        // determines the layout of the serialized data.
        ::epserde::traits::hash_usize(hasher, ::core::mem::size_of::<Self>());

        // Hash in representation data.
        #(
            ::epserde::traits::hash_str(hasher, #repr_attrs);
        )*

        // Hash in all fields. Variants overlay the same region, so each one
        // starts at the offset of the type.
        let old_offset_of = *offset_of;
        #(
            *offset_of = old_offset_of;
            #align_hashes
        )*

        // Advance offset_of by the size of Self. The walk above stops at the
        // end of the last field (for enums, of the last variant), so it does
        // not account for any trailing padding, or for longer variants.
        //
        // The padding preceding Self in a parent zero-copy type is not added,
        // so if there is any, the offsets of the following fields are wrong.
        // As a consequence, in rare cases the hash is the same for two 32-bit
        // architectures on which the layout of the parent is different, as
        // they align u64 differently. Aligning offset_of to align_of::<Self>()
        // before the walk would fix the problem, but it would change the hash
        // of existing data, so it requires a new minor version of the format,
        // with data of the previous one still checked against this hash.
        *offset_of = old_offset_of + ::core::mem::size_of::<Self>();
    }
}

/// Generates the where clause for the implementation of `TypeHash`,
/// `AlignHash`, or `PadTo`, which is given by `trait_bound`.
///
/// The where clause imposes the trait being implemented as a bound on the types
/// of the fields, for zero-copy types, or on their associated serialization
/// types, for deep-copy types.
fn gen_where_clause(
    ctx: &TypeInfoContext,
    field_types: &[&syn::Type],
    trait_bound: proc_macro2::TokenStream,
) -> WhereClause {
    let mut where_clause = ctx.where_clause.clone();
    for field_type in field_types {
        where_clause.predicates.push(if ctx.is_zero_copy {
            // In zero-copy types bounds are propagated on the types
            // themselves, as the serialization types are always Self
            syn::parse_quote!(#field_type: #trait_bound)
        } else {
            // In deep-copy types bounds are propagated on the
            // serialization types
            syn::parse_quote!(#field_type: ::epserde::ser::SerInner<SerType: #trait_bound>)
        });
    }
    where_clause
}

/// Generates the implementations of `TypeHash`, `AlignHash`, and, for zero-copy
/// types, `PadTo`.
///
/// The arguments are the types of all fields (for enums, of all variants), the
/// code hashing names and types of the fields, and the code computing the
/// alignment hash of each group of fields (see [`gen_align_hash_body`]).
pub(crate) fn gen_type_info_traits(
    ctx: TypeInfoContext,
    field_types: &[&syn::Type],
    type_hashes: &[proc_macro2::TokenStream],
    align_hashes: &[proc_macro2::TokenStream],
) -> proc_macro2::TokenStream {
    let name = &ctx.name;
    let generics_for_impl = &ctx.generics_for_impl;
    let generics_for_type = &ctx.generics_for_type;

    let where_clause = |trait_bound| gen_where_clause(&ctx, field_types, trait_bound);
    let type_hash_where_clause = where_clause(quote!(::epserde::traits::TypeHash));
    let align_hash_where_clause = where_clause(quote!(::epserde::traits::AlignHash));
    let type_hash_body = gen_type_hash_body(&ctx, type_hashes);
    let align_hash_body = gen_align_hash_body(&ctx, align_hashes);

    let pad_to_impl = ctx.is_zero_copy.then(|| {
        let where_clause = where_clause(quote!(::epserde::traits::PadTo));
        quote! {
            #[automatically_derived]
            impl #generics_for_impl ::epserde::traits::PadTo for #name #generics_for_type #where_clause {
                const PAD_TO: usize = {
                    #[allow(unused_mut)]
                    let mut pad_to = ::core::mem::align_of::<Self>();
                    #(
                        pad_to = ::epserde::deser::__max_align(
                            pad_to,
                            <#field_types as ::epserde::traits::PadTo>::PAD_TO,
                        );
                    )*
                    pad_to
                };
            }
        }
    });

    quote! {
        #[automatically_derived]
        impl #generics_for_impl ::epserde::traits::TypeHash for #name #generics_for_type #type_hash_where_clause {
            fn type_hash(hasher: &mut impl ::core::hash::Hasher) {
                #type_hash_body
            }
        }

        #[automatically_derived]
        impl #generics_for_impl ::epserde::traits::AlignHash for #name #generics_for_type #align_hash_where_clause {
            fn align_hash(
                hasher: &mut impl ::core::hash::Hasher,
                offset_of: &mut usize,
            ) {
                #align_hash_body
            }
        }

        #pad_to_impl
    }
}

/// Implements the [`TypeInfo`] derive macro.
///
/// [`TypeInfo`]: derive@crate::TypeInfo
pub(crate) fn derive(mut derive_input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    derive_input.generics.make_where_clause();
    let (generics_for_impl, generics_for_type, where_clause) =
        derive_input.generics.split_for_impl();
    let where_clause = where_clause.unwrap();

    let attrs = parse_epserde_attrs(&derive_input)?;

    let no_effect = |tokens: &dyn quote::ToTokens, name: &str, what: &str| {
        syn::Error::new_spanned(
            tokens,
            format!(
                "`{name}` has no effect on `derive(TypeInfo)`; it only affects the {what} generated by `derive(Epserde)`"
            ),
        )
    };
    if let Some(ident) = attrs.full_copy_params.first() {
        return Err(no_effect(ident, "full_copy", "deserialization type"));
    }
    if let Some(ident) = attrs.phantom_params.first() {
        return Err(no_effect(ident, "phantom", "impls"));
    }
    if let Some(pred) = attrs.deser_bounds.first().or(attrs.ser_bounds.first()) {
        return Err(no_effect(pred, "bound", "impls"));
    }
    if let Some(path) = &attrs.deser_attr {
        return Err(no_effect(path, "deser", "impls"));
    }
    for attr in &derive_input.attrs {
        if attr.path().is_ident("epserde") {
            // The attributes with arguments have been rejected above
            attr.parse_nested_meta(|meta| {
                match ["no_padding", "no_bit_scan", "no_utf8_scan"]
                    .into_iter()
                    .find(|name| meta.path.is_ident(name))
                {
                    Some(name) => Err(no_effect(&meta.path, name, "assertions")),
                    None => Ok(()),
                }
            })?;
        }
    }
    const FIELD_ATTR_MSG: &str = "field-level `#[epserde(...)]` attributes have no effect on \
         `derive(TypeInfo)`; they only affect `derive(Epserde)`";
    const VARIANT_ATTR_MSG: &str = "`#[epserde(...)]` attributes are not supported on enum \
         variants";
    match &derive_input.data {
        Data::Struct(s) => s
            .fields
            .iter()
            .try_for_each(|f| reject_epserde_attrs(&f.attrs, FIELD_ATTR_MSG)),
        Data::Enum(e) => e.variants.iter().try_for_each(|v| {
            reject_epserde_attrs(&v.attrs, VARIANT_ATTR_MSG)?;
            v.fields
                .iter()
                .try_for_each(|f| reject_epserde_attrs(&f.attrs, FIELD_ATTR_MSG))
        }),
        // Unions are rejected as unsupported in type_info_derive_impl.
        Data::Union(_) => Ok(()),
    }?;
    let (_, _type_params, const_params, lifetime_params) = get_type_const_params(&derive_input);
    check_zero_copy_lifetimes(&lifetime_params, attrs.is_zero_copy)?;

    type_info_derive_impl(
        &derive_input,
        const_params,
        generics_for_impl,
        generics_for_type,
        where_clause,
        attrs.is_zero_copy,
    )
}

/// Completes the [`TypeInfo`] derive macro using precomputed data.
///
/// This function is used by the [`Epserde`] derive macro to
/// avoid recomputing the same data twice.
///
/// [`Epserde`]: derive@crate::Epserde
/// [`TypeInfo`]: derive@crate::TypeInfo
pub(crate) fn type_info_derive_impl(
    derive_input: &DeriveInput,
    const_params: Vec<&syn::ConstParam>,
    generics_for_impl: ImplGenerics<'_>,
    generics_for_type: TypeGenerics<'_>,
    where_clause: &WhereClause,
    is_zero_copy: bool,
) -> syn::Result<proc_macro2::TokenStream> {
    // Add reprs, normalized and sorted (order does not matter)
    let repr_attrs = repr_hints(&derive_input.attrs)?;

    let ctx = TypeInfoContext {
        name: &derive_input.ident,
        const_params,
        generics_for_type,
        generics_for_impl,
        where_clause,
        is_zero_copy,
        repr_attrs,
    };

    match &derive_input.data {
        Data::Struct(s) => Ok(gen_struct_type_info_impl(ctx, s)),
        Data::Enum(e) => Ok(gen_enum_type_info_impl(ctx, e)),
        Data::Union(_) => Err(syn::Error::new_spanned(
            &derive_input.ident,
            "union types are not supported",
        )),
    }
}
