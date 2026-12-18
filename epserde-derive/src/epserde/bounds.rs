/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the where clauses and substituted generics of the derived
//! impls.

use quote::quote;
use std::collections::HashSet;
use syn::{
    BoundLifetimes, DeriveInput, GenericParam, LifetimeParam, PredicateType, TypeParamBound,
    WhereClause, WherePredicate,
    punctuated::Punctuated,
    token::{self, Plus},
};

use super::EpserdeContext;
use crate::utils::empty_where_clause;

/// For each bounded type parameter that is substituted in an associated
/// (de)serialization type, bounds that substituted form with the same trait
/// bounds as the parameter.
///
/// The two substitution sets differ: `SerType` substitutes every [replaceable]
/// parameter, whereas `DeserType` omits those listed in
/// `#[epserde(full_copy(...))]` and those occurring only in full-copy fields. A
/// parameter substituted in `SerType` but not in `DeserType` appears as
/// `SerType<T>` (so its bounds propagate on the ser side) but is kept verbatim
/// as `T` in `DeserType<'a>` (so it carries its own declared bounds through the
/// impl generics, and needs no `DeserType<'a, T>` bound).
///
/// # Arguments
///
/// * `derive_input` - The item being derived, whose generic parameters carry
///   the trait bounds to propagate.
///
/// * `params` - All [replaceable] parameters; for each, a `SerType<T>` bound is
///   added to `ser_where_clause`.
///
/// * `eps_params` - All ε-copy parameters; for each, a `DeserType<'a, T>` bound
///   is added to `deser_where_clause`.
///
/// * `ser_where_clause` - The `SerInner` where clause, extended in place.
///
/// * `deser_where_clause` - The `DeserFullInner`/`DeserEpsInner` where clause, extended in place.
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn bound_ser_deser_types(
    derive_input: &DeriveInput,
    params: &HashSet<&syn::Ident>,
    eps_params: &HashSet<&syn::Ident>,
    ser_where_clause: &mut WhereClause,
    deser_where_clause: &mut WhereClause,
) {
    // If there are bounded type parameters which are substituted, we
    // need to impose the same bounds on the associated SerType/DeserType.
    for param in &derive_input.generics.params {
        if let syn::GenericParam::Type(t) = param {
            let ident = &t.ident;

            // Relaxed bounds (?Sized) cannot be transplanted: Rust permits
            // them only on the type parameters of the item itself, not on
            // arbitrary bounded types in a where clause. Dropping them is
            // sound, as the substituted forms are used as arguments of the
            // very type that declares the parameter ?Sized.
            let bounds: Punctuated<TypeParamBound, Plus> = t
                .bounds
                .iter()
                .filter(|b| {
                    !matches!(b, TypeParamBound::Trait(tb)
                        if matches!(tb.modifier, syn::TraitBoundModifier::Maybe(_)))
                })
                .cloned()
                .collect();

            if bounds.is_empty() {
                continue;
            }

            // Add the trait bounds of the type to the DeserType, but only for
            // parameters actually substituted on the deser side.
            if eps_params.contains(ident) {
                // The lifetime of the DeserType
                let mut lifetimes = Punctuated::new();
                lifetimes.push(GenericParam::Lifetime(LifetimeParam {
                    attrs: vec![],
                    lifetime: syn::Lifetime::new(
                        "'__epserde__desertype",
                        proc_macro2::Span::call_site(),
                    ),
                    colon_token: None,
                    bounds: Punctuated::new(),
                }));

                deser_where_clause
                    .predicates
                    .push(WherePredicate::Type(PredicateType {
                        lifetimes: Some(BoundLifetimes {
                            for_token: token::For::default(),
                            lt_token: token::Lt::default(),
                            lifetimes,
                            gt_token: token::Gt::default(),
                        }),
                        bounded_ty: syn::parse_quote!(
                            ::epserde::deser::DeserType<'__epserde__desertype, #ident>
                        ),
                        colon_token: token::Colon::default(),
                        bounds: bounds.clone(),
                    }));
            }

            // Add the trait bounds of the type to the SerType.
            if params.contains(ident) {
                ser_where_clause
                    .predicates
                    .push(WherePredicate::Type(PredicateType {
                        lifetimes: None,
                        bounded_ty: syn::parse_quote!(
                            ::epserde::ser::SerType<#ident>
                        ),
                        colon_token: token::Colon::default(),
                        bounds,
                    }));
            }
        }
    }
}

/// Adds to the (de)serialization where clauses the bounds for the given field
/// type.
///
/// The deser side always gets `ty: DeserFullInner + DeserEpsInner`. The ser side gets `ty:
/// SerInner` for a deep-copy type, or `ty: ZeroCopy` for a zero-copy type
/// (every field of a zero-copy type must itself be zero-copy). The deser side
/// stays at `DeserFullInner`/`DeserEpsInner` even for zero-copy types: we cannot impose
/// `DeserType<'_> = &Self` because of primitive types.
pub(crate) fn add_ser_deser_trait_bounds(
    ty: &syn::Type,
    is_zero_copy: bool,
    ser_where_clause: &mut syn::WhereClause,
    deser_where_clause: &mut syn::WhereClause,
) {
    if is_zero_copy {
        // All fields of zero-copy types must be zero-copy
        ser_where_clause.predicates.push(syn::parse_quote!(
            #ty: ::epserde::traits::copy_type::ZeroCopy
        ));
    } else {
        ser_where_clause.predicates.push(syn::parse_quote!(
            #ty: ::epserde::ser::SerInner
        ));
    }

    // Note that we cannot impose DeserType<'_> = &Self in the zero-copy case
    // because of primitive types
    deser_where_clause.predicates.push(syn::parse_quote!(
        #ty: ::epserde::deser::DeserFullInner + ::epserde::deser::DeserEpsInner
    ));
}

/// Generates generics for the deserialization type by replacing ε-copy
/// type parameters with their associated deserialization type.
pub(crate) fn gen_generics_for_deser_type(
    ctx: &EpserdeContext,
    eps_params: &HashSet<&syn::Ident>,
) -> Vec<proc_macro2::TokenStream> {
    ctx.type_const_params
        .iter()
        .map(|ident| {
            if eps_params.contains(ident) {
                quote!(::epserde::deser::DeserType<'__epserde__desertype, #ident>)
            } else {
                quote!(#ident)
            }
        })
        .collect()
}

/// Generates generics for the serialization type by replacing every
/// [replaceable] parameter with its associated serialization type.
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn gen_generics_for_ser_type(
    ctx: &EpserdeContext,
    params: &HashSet<&syn::Ident>,
) -> Vec<proc_macro2::TokenStream> {
    ctx.type_const_params
        .iter()
        .map(|ident| {
            if params.contains(ident) {
                quote!(::epserde::ser::SerType<#ident>)
            } else {
                quote!(#ident)
            }
        })
        .collect()
}

/// Generates where clauses for `SerInner` and `DeserFullInner`/`DeserEpsInner`
/// implementations.
///
/// The where clauses bound all field types with the trait being implemented,
/// thus propagating recursively (de)serializability.
///
/// `full_deser_fields[i]` is `true` when field `i` is full-copy (see
/// [`classify_field`]).
///
/// For ε-copy fields the field-type bound is suppressed: it would shadow the
/// impl's `DeserType<'_>` projection ([Rust issue #152409]), making the derived
/// `_deser_eps_inner` body fail to type-check. The per-parameter `T:
/// SerInner`/`T: DeserFullInner + DeserEpsInner` bounds emitted by the caller are sufficient for
/// Rust to resolve impls of wrappers whose `DeserType<'_>` does not depend on
/// whether `T` is zero-copy or deep-copy (`Box<T>`, `Rc<T>`, `Arc<T>`,
/// `Option<T>`, `Range<T>`, tuples).
///
/// For types whose `DeserType<'_>` does depend on it (`Vec<T>`, `Box<[T]>`,
/// `[T; N]`), the user must additionally bound `T: ZeroCopy` or `T: DeepCopy`;
/// the derive does not emit those bounds because the choice is not derivable
/// from the field type alone.
///
/// [`classify_field`]: crate::epserde::classify::FieldClassification::classify_field
/// [Rust issue #152409]: https://github.com/rust-lang/rust/issues/152409
pub(crate) fn gen_ser_deser_where_clauses(
    field_types: &[&syn::Type],
    is_zero_copy: bool,
    full_deser_fields: &[bool],
) -> (WhereClause, WhereClause) {
    debug_assert_eq!(field_types.len(), full_deser_fields.len());
    let mut ser_where_clause = empty_where_clause();
    let mut deser_where_clause = empty_where_clause();

    // Add trait bounds for the field types, except for those of ε-copy fields.
    //
    // The SerInner bound would be harmless, as SerType appears only at the type
    // level, but we drop it together with the DeserFullInner/DeserEpsInner bound for symmetry.
    //
    // The DeserFullInner/DeserEpsInner bound could be replaced by one specifying the expected
    // deserialization type, for<'a> FieldType: HasDeserType<DeserType<'a> = ...>,
    // but then a wrong substitution would be reported where the type is used,
    // and not where it is defined, and the types of the fields, possibly
    // private, would be part of the public where clause.
    for (field_type, &is_full) in field_types.iter().zip(full_deser_fields) {
        if !is_zero_copy && !is_full {
            continue;
        }
        add_ser_deser_trait_bounds(
            field_type,
            is_zero_copy,
            &mut ser_where_clause,
            &mut deser_where_clause,
        );
    }

    (ser_where_clause, deser_where_clause)
}
