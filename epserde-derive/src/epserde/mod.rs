/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementation of the [`Epserde`] derive macro.
//!
//! [`Epserde`]: derive@crate::Epserde

pub(crate) mod bounds;
pub(crate) mod checked;
pub(crate) mod checks;
pub(crate) mod classify;
pub(crate) mod enums;
pub(crate) mod helpers;
pub(crate) mod padding;
pub(crate) mod structs;
pub(crate) mod valid_bits;

use quote::quote;
use std::collections::HashSet;
use syn::{Data, DeriveInput, ImplGenerics, TypeGenerics, WhereClause};

use crate::attrs::{EpserdeAttrs, parse_epserde_attrs, reject_epserde_attrs};
use crate::type_info::type_info_derive_impl;
use crate::utils::{check_zero_copy_lifetimes, get_type_const_params, lifetimes_in};
use checked::gen_attribute_assertions;
use classify::has_repl_param;
use enums::gen_epserde_enum_impl;
use helpers::gen_zero_copy_impl;
use structs::gen_epserde_struct_impl;

/// Context structure for the [`Epserde`] derive macro.
///
/// [`Epserde`]: derive@crate::Epserde
pub(crate) struct EpserdeContext<'a> {
    /// The original derive input.
    pub(crate) derive_input: &'a DeriveInput,
    /// Identifiers of type and const parameters, in order of appearance.
    pub(crate) type_const_params: Vec<&'a syn::Ident>,
    /// Lifetime parameters, in order of appearance. A field whose type
    /// mentions one, and that is not marked `#[epserde(force_full_copy)]`, is
    /// ε-copy, and the deserialization type replaces the lifetime (see
    /// [`classify_field`]).
    ///
    /// [`classify_field`]: crate::epserde::classify::FieldClassification::classify_field
    pub(crate) lifetime_params: Vec<&'a syn::Lifetime>,
    /// Type parameters eligible for substitution: the declared type
    /// parameters minus those declared phantom by the type-level
    /// `#[epserde(phantom(...))]` attribute. The [replaceable]-parameter walk
    /// matches against this set only, so phantom parameters are left
    /// completely untouched (no substitution, no bounds).
    ///
    /// [replaceable]: crate::epserde::classify::collect_repl_param_occs
    pub(crate) repl_params: HashSet<&'a syn::Ident>,
    /// Type parameters pinned to full-copy deserialization by the type-level
    /// `#[epserde(full_copy(...))]` attribute, as a subset of the declared type
    /// parameters.
    pub(crate) forced_params: HashSet<&'a syn::Ident>,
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
    /// The parsed attributes of the type.
    pub(crate) attrs: EpserdeAttrs,
}

/// Resolves the type-parameter identifiers listed in a type-level attribute
/// (`full_copy(...)` or `phantom(...)`) against the declared parameters of the
/// type.
///
/// Returns, for each listed identifier, the corresponding declared parameter
/// paired with the listed occurrence, which carries the span diagnostics
/// should point at. Errors on a zero-copy type (with the given
/// `zero_copy_error` reason), on a const parameter, and on an identifier that
/// is not a declared type parameter.
fn resolve_param_list<'a, 'b>(
    listed: &'b [syn::Ident],
    attr_name: &str,
    is_zero_copy: bool,
    zero_copy_error: &str,
    type_params: &HashSet<&'a syn::Ident>,
    const_params: &[&'a syn::ConstParam],
    type_ident: &syn::Ident,
) -> syn::Result<Vec<(&'a syn::Ident, &'b syn::Ident)>> {
    let mut out = Vec::new();
    for ident in listed {
        if is_zero_copy {
            return Err(syn::Error::new_spanned(ident, zero_copy_error));
        }
        if let Some(decl) = type_params.iter().copied().find(|p| **p == *ident) {
            out.push((decl, ident));
        } else if const_params.iter().any(|p| p.ident == *ident) {
            return Err(syn::Error::new_spanned(
                ident,
                format!(
                    "`{attr_name}(...)` expects a type parameter, but `{ident}` is a const parameter"
                ),
            ));
        } else {
            return Err(syn::Error::new_spanned(
                ident,
                format!("`{ident}` is not a type parameter of `{type_ident}`"),
            ));
        }
    }
    Ok(out)
}

/// Implements the [`Epserde`] derive macro.
///
/// [`Epserde`]: derive@crate::Epserde
pub(crate) fn derive(mut derive_input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    derive_input.generics.make_where_clause();
    let (generics_for_impl, generics_for_type, where_clause) =
        derive_input.generics.split_for_impl();
    let where_clause = where_clause.unwrap();

    let attrs = parse_epserde_attrs(&derive_input)?;
    let (type_const_params, type_params, const_params, lifetime_params) =
        get_type_const_params(&derive_input);
    check_zero_copy_lifetimes(&lifetime_params, attrs.is_zero_copy)?;

    // The attributes concerning ε-copy deserialization have no effect on a
    // type supporting full-copy deserialization only.
    if !attrs.deser_eps {
        if let Some(ident) = attrs.full_copy_params.first() {
            return Err(syn::Error::new_spanned(
                ident,
                "`full_copy(...)` has no effect with `deser(full)`, as every field is read in full",
            ));
        }
        if let Some(pred) = attrs.deser_bounds.first() {
            return Err(syn::Error::new_spanned(
                pred,
                "`bound(deser = \"...\")` has no effect with `deser(full)`, as the type has no deserialization type",
            ));
        }
    }

    if let (true, Some(pred)) = (
        attrs.is_zero_copy,
        attrs.deser_bounds.first().or(attrs.ser_bounds.first()),
    ) {
        return Err(syn::Error::new_spanned(
            pred,
            "`bound(...)` cannot be used on a zero-copy type, as it performs no substitution: \
             write the bound in the declaration of the type",
        ));
    }

    // Validate the type-level #[epserde(full_copy(...))] attribute and build
    // the set of forced parameters, referencing the declared type parameters.
    let forced_params: HashSet<&syn::Ident> = resolve_param_list(
        &attrs.full_copy_params,
        "full_copy",
        attrs.is_zero_copy,
        "`full_copy(...)` cannot be used on a zero-copy type, as its deserialization type is a reference",
        &type_params,
        &const_params,
        &derive_input.ident,
    )?
    .into_iter()
    .map(|(decl, _)| decl)
    .collect();

    // Validate the type-level #[epserde(phantom(...))] attribute and build the
    // set of substitutable parameters: the declared type parameters minus the
    // phantom ones, which must be left completely untouched.
    let mut repl_params = type_params.clone();
    for (decl, ident) in resolve_param_list(
        &attrs.phantom_params,
        "phantom",
        attrs.is_zero_copy,
        "`phantom(...)` cannot be used on a zero-copy type, as it performs no substitution",
        &type_params,
        &const_params,
        &derive_input.ident,
    )? {
        if forced_params.contains(decl) {
            return Err(syn::Error::new_spanned(
                ident,
                format!("`{ident}` cannot be listed both in `phantom(...)` and `full_copy(...)`"),
            ));
        }
        repl_params.remove(decl);
    }

    // Validate per-field epserde attributes: the only valid field-level key is
    // force_full_copy, which must be on a field that is ε-copy without it, that
    // is, whose type contains one of these parameters or a lifetime parameter.
    let eps_candidates = &repl_params - &forced_params;
    let validate_field = |field: &syn::Field| -> Result<(), syn::Error> {
        for attr in &field.attrs {
            if !attr.meta.path().is_ident("epserde") {
                continue;
            }
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("force_full_copy") {
                    if meta.input.peek(syn::token::Paren) {
                        return Err(meta.error(
                            "`force_full_copy` is a field-level marker and takes no arguments; \
                             use `#[epserde(force_full_copy)]`",
                        ));
                    }
                    if attrs.is_zero_copy {
                        return Err(
                            meta.error("`force_full_copy` cannot appear inside a zero-copy type")
                        );
                    }
                    if !attrs.deser_eps {
                        return Err(meta.error(
                            "`force_full_copy` has no effect with `deser(full)`, as every field is read in full",
                        ));
                    }
                    let ty = &field.ty;
                    if !has_repl_param(ty, &eps_candidates)
                        && !lifetimes_in(quote!(#ty))
                            .iter()
                            .any(|lifetime| lifetime_params.contains(&lifetime))
                    {
                        return Err(meta.error(
                            "`force_full_copy` has no effect, as the field is full-copy also without it: \
                             its type contains no type or lifetime parameter to be replaced",
                        ));
                    }
                    return Ok(());
                }
                Err(meta.error("expected `force_full_copy`"))
            })?;
        }
        Ok(())
    };

    let validate_fields = |fields: &syn::Fields| -> Result<(), syn::Error> {
        for field in fields {
            validate_field(field)?;
        }
        Ok(())
    };

    match &derive_input.data {
        Data::Struct(s) => validate_fields(&s.fields),
        Data::Enum(e) => e.variants.iter().try_for_each(|v| {
            reject_epserde_attrs(
                &v.attrs,
                "`#[epserde(...)]` attributes are not supported on enum variants; \
                 place field-level markers such as `force_full_copy` on the fields of the variant",
            )?;
            validate_fields(&v.fields)
        }),
        Data::Union(_) => Ok(()),
    }?;

    let ctx = EpserdeContext {
        derive_input: &derive_input,
        type_const_params,
        lifetime_params,
        repl_params,
        forced_params,
        generics_for_impl,
        generics_for_type,
        where_clause,
        attrs,
    };

    let mut out = match &derive_input.data {
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                &derive_input.ident,
                "union types are not supported",
            ));
        }
        _ if ctx.attrs.is_zero_copy => gen_zero_copy_impl(&ctx),
        Data::Struct(s) => gen_epserde_struct_impl(&ctx, s)?,
        Data::Enum(e) => gen_epserde_enum_impl(&ctx, e)?,
    };

    out.extend(gen_attribute_assertions(&ctx));

    // Automatically derive type info
    out.extend(type_info_derive_impl(
        &derive_input,
        const_params,
        ctx.generics_for_impl,
        ctx.generics_for_type,
        ctx.where_clause,
        ctx.attrs.is_zero_copy,
    )?);

    Ok(out)
}
