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
use crate::utils::{empty_where_clause, type_diag_span};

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
///   is added to each of `deser_where_clauses`.
///
/// * `eps_lifetimes` - All ε-copy lifetime parameters; in the bounds on
///   `DeserType<'a, T>` they are replaced by `'a`, as in the deserialization
///   type.
///
/// * `ser_where_clause` - The `SerInner` where clause, extended in place.
///
/// * `deser_where_clauses` - The where clauses of the implementations in which
///   the replacement happens (`HasDeserType` and `DeserEpsInner`), extended in
///   place.
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn bound_ser_deser_types(
    derive_input: &DeriveInput,
    params: &HashSet<&syn::Ident>,
    eps_params: &HashSet<&syn::Ident>,
    eps_lifetimes: &HashSet<&syn::Lifetime>,
    ser_where_clause: &mut WhereClause,
    deser_where_clauses: &mut [&mut WhereClause],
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

                let predicate = WherePredicate::Type(PredicateType {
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
                    // A bound such as T: 'a, where 'a is an ε-copy lifetime
                    // parameter, concerns the lifetime that replaces 'a
                    bounds: bounds
                        .iter()
                        .cloned()
                        .map(|bound| {
                            syn::fold::Fold::fold_type_param_bound(
                                &mut EpsLifetimeSubst(eps_lifetimes),
                                bound,
                            )
                        })
                        .collect(),
                });
                for deser_where_clause in deser_where_clauses.iter_mut() {
                    deser_where_clause.predicates.push(predicate.clone());
                }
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

/// Replaces each ε-copy lifetime parameter with the lifetime of the
/// deserialization type.
struct EpsLifetimeSubst<'a>(&'a HashSet<&'a syn::Lifetime>);

impl syn::fold::Fold for EpsLifetimeSubst<'_> {
    fn fold_lifetime(&mut self, lifetime: syn::Lifetime) -> syn::Lifetime {
        if self.0.contains(&lifetime) {
            syn::Lifetime::new("'__epserde__desertype", lifetime.span())
        } else {
            lifetime
        }
    }
}

/// Generates generics for the deserialization type by replacing ε-copy
/// lifetime parameters with the lifetime of the deserialization type, and
/// ε-copy type parameters with their associated deserialization type.
pub(crate) fn gen_generics_for_deser_type(
    ctx: &EpserdeContext,
    eps_params: &HashSet<&syn::Ident>,
    eps_lifetimes: &HashSet<&syn::Lifetime>,
) -> Vec<proc_macro2::TokenStream> {
    let lifetimes = ctx.lifetime_params.iter().map(|lifetime| {
        if eps_lifetimes.contains(lifetime) {
            quote!('__epserde__desertype)
        } else {
            quote!(#lifetime)
        }
    });
    let type_const_params = ctx.type_const_params.iter().map(|ident| {
        if eps_params.contains(ident) {
            quote!(::epserde::deser::DeserType<'__epserde__desertype, #ident>)
        } else {
            quote!(#ident)
        }
    });
    lifetimes.chain(type_const_params).collect()
}

/// Generates generics for the serialization type by replacing every
/// [replaceable] parameter with its associated serialization type. Lifetime
/// parameters are left untouched.
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn gen_generics_for_ser_type(
    ctx: &EpserdeContext,
    params: &HashSet<&syn::Ident>,
) -> Vec<proc_macro2::TokenStream> {
    let lifetimes = ctx.lifetime_params.iter().map(|lifetime| quote!(#lifetime));
    let type_const_params = ctx.type_const_params.iter().map(|ident| {
        if params.contains(ident) {
            quote!(::epserde::ser::SerType<#ident>)
        } else {
            quote!(#ident)
        }
    });
    lifetimes.chain(type_const_params).collect()
}

/// The where clauses generated by [`gen_ser_deser_where_clauses`], one for
/// each implementation.
pub(crate) struct WhereClauses {
    /// The where clause of the `SerInner` implementation.
    pub(crate) ser: WhereClause,
    /// The where clause of the `HasDeserType` implementation.
    pub(crate) has_deser_type: WhereClause,
    /// The where clause of the `DeserFullInner` implementation.
    pub(crate) deser_full: WhereClause,
    /// The where clause of the `DeserEpsInner` implementation.
    pub(crate) deser_eps: WhereClause,
}

/// Generates the bounds on the types of the fields of the where clauses of the
/// `SerInner`, `HasDeserType`, `DeserFullInner`, and `DeserEpsInner`
/// implementations, thus propagating recursively (de)serializability.
///
/// `full_deser_fields[i]` is `true` when field `i` is full-copy (see
/// [`classify_field`]).
///
/// For a zero-copy type every field type is bound by `ZeroCopy` in the
/// `SerInner` implementation (all fields of a zero-copy type must be
/// zero-copy), and by `DeserFullInner + DeserEpsInner` in the three
/// deserialization implementations (we cannot impose `DeserType<'_> = &Self`
/// because of primitive types).
///
/// For a deep-copy type:
///
/// - full-copy deserialization reads every field in full, so the
///   `DeserFullInner` implementation bounds the type of every field with
///   `DeserFullInner`; as the implementation mentions no deserialization type,
///   the bound applies to ε-copy fields, too;
///
/// - ε-copy deserialization reads in full the full-copy fields, so the
///   `DeserEpsInner` implementation bounds their types with `DeserFullInner`,
///   and the `SerInner` implementation with `SerInner`;
///
/// - the slot of a full-copy field in the deserialization type is the type of
///   the field, so the `HasDeserType` implementation needs no bound for it.
///
/// For ε-copy fields the field-type bound is suppressed in the `SerInner`,
/// `HasDeserType`, and `DeserEpsInner` implementations: it would shadow the
/// impl's `DeserType<'_>` projection ([Rust issue #152409]), making the derived
/// `_deser_eps_inner` body fail to type-check. The per-parameter bounds emitted
/// by the caller are sufficient for Rust to resolve impls of wrappers whose
/// `DeserType<'_>` does not depend on whether `T` is zero-copy or deep-copy
/// (`Box<T>`, `Rc<T>`, `Arc<T>`, `Option<T>`, `Range<T>`, tuples).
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
) -> WhereClauses {
    debug_assert_eq!(field_types.len(), full_deser_fields.len());
    let mut ser = empty_where_clause();
    let mut has_deser_type = empty_where_clause();
    let mut deser_full = empty_where_clause();
    let mut deser_eps = empty_where_clause();

    // The SerInner bound on the type of an ε-copy field would be harmless, as
    // SerType appears only at the type level, but we drop it together with the
    // deserialization bounds for symmetry.
    //
    // The deserialization bounds on the type of an ε-copy field could be
    // replaced by one specifying the expected deserialization type, for<'a>
    // FieldType: HasDeserType<DeserType<'a> = ...>, but then a wrong
    // substitution would be reported where the type is used, and not where it
    // is defined, and the types of the fields, possibly private, would be part
    // of the public where clause.
    for (ty, &is_full) in field_types.iter().zip(full_deser_fields) {
        if is_zero_copy {
            ser.predicates.push(syn::parse_quote!(
                #ty: ::epserde::traits::copy_type::ZeroCopy
            ));
            for where_clause in [&mut has_deser_type, &mut deser_full, &mut deser_eps] {
                where_clause.predicates.push(syn::parse_quote!(
                    #ty: ::epserde::traits::copy_type::ZeroCopy
                ));
            }
            continue;
        }

        // The deserialization bounds are located at the type of the field,
        // so that an error on a type that mentions no parameter, which is
        // reported where the type is defined, points at the field.
        let span = type_diag_span(ty);
        deser_full.predicates.push(syn::parse_quote_spanned!(span=>
            #ty: ::epserde::deser::DeserFullInner
        ));
        if is_full {
            ser.predicates.push(syn::parse_quote!(
                #ty: ::epserde::ser::SerInner
            ));
            deser_eps.predicates.push(syn::parse_quote_spanned!(span=>
                #ty: ::epserde::deser::DeserFullInner
            ));
        }
    }

    WhereClauses {
        ser,
        has_deser_type,
        deser_full,
        deser_eps,
    }
}
