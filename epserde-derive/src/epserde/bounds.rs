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
    DeriveInput, GenericArgument, PathArguments, PredicateType, TypeParamBound, WhereClause,
    WherePredicate,
    fold::{self, Fold},
    token,
};

use super::EpserdeContext;
use crate::utils::type_diag_span;

/// Adds to the where clauses of the implementations the predicates that make the
/// associated (de)serialization types well formed.
///
/// The predicates of the type are the bounds in the list of its parameters and
/// the predicates on types of its where clause. They must hold also after the
/// substitution of the parameters, so for each predicate in which a parameter
/// is substituted, in the bounded type or in the bounds, we add the predicate
/// resulting from the substitution (e.g., `T: AsRef<U>` yields
/// `SerType<T>: AsRef<SerType<U>>`).
///
/// The two substitution sets differ: `SerType` substitutes every [replaceable]
/// parameter, whereas `DeserType` omits those listed in
/// `#[epserde(full_copy(...))]` and those occurring only in full-copy fields,
/// which are kept verbatim.
///
/// An associated type must be written with its trait, as in `<T as
/// Trait>::Assoc`: `T::Assoc` is left verbatim, as the macro does not know the
/// trait, without which the associated type of the substituted parameter cannot
/// be written.
///
/// On the deserialization side, a bound with an associated-type binding in
/// which a parameter is substituted is usually omitted (see
/// [`subst_deser_predicate`]): this is the case of the bound stating that the
/// deserialization type of a parameter is the parameter itself (`T: for<'a>
/// Deser<Type<'a> = T>`).
///
/// # Arguments
///
/// * `derive_input` - The item being derived.
///
/// * `params` - All [replaceable] parameters, which are replaced in the
///   predicates added to `ser_where_clause`.
///
/// * `eps_params` - All ε-copy parameters, which are replaced in the predicates
///   added to each of `deser_where_clauses`.
///
/// * `eps_lifetimes` - All ε-copy lifetime parameters, which are replaced in the
///   predicates added to each of `deser_where_clauses` by the lifetime of the
///   deserialization type.
///
/// * `ser_where_clause` - The `SerInner` where clause, extended in place.
///
/// * `deser_where_clauses` - The where clauses of the implementations in which
///   the replacement happens (`Deser` and `DeserEpsInner`), extended in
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
    let generics = &derive_input.generics;
    let param_preds = generics.type_params().map(|param| {
        let ident = &param.ident;
        PredicateType {
            lifetimes: None,
            bounded_ty: syn::parse_quote!(#ident),
            colon_token: token::Colon::default(),
            bounds: param.bounds.clone(),
        }
    });
    let where_preds = generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates)
        .filter_map(|pred| match pred {
            WherePredicate::Type(pred) => Some(pred.clone()),
            // Predicates on lifetimes contain no type
            _ => None,
        });

    let no_lifetimes = HashSet::new();
    for mut pred in param_preds.chain(where_preds) {
        // Relaxed bounds (?Sized) cannot be transplanted: Rust permits them
        // only on the type parameters of the item itself, not on arbitrary
        // bounded types in a where clause. Dropping them is sound, as the
        // substituted forms are used as arguments of the very type that
        // declares the parameter ?Sized.
        pred.bounds = pred
            .bounds
            .into_iter()
            .filter(|bound| {
                !matches!(bound, TypeParamBound::Trait(bound)
                    if matches!(bound.modifier, syn::TraitBoundModifier::Maybe(_)))
            })
            .collect();
        if pred.bounds.is_empty() {
            continue;
        }

        let mut ser_subst = ParamSubst::new(
            params,
            &no_lifetimes,
            |ident| syn::parse_quote!(::epserde::ser::SerType<#ident>),
        );
        let ser_pred = ser_subst.fold_predicate_type(pred.clone());
        if ser_subst.replaced {
            ser_where_clause
                .predicates
                .push(WherePredicate::Type(ser_pred));
        }

        let mut deser_subst = ParamSubst::new(
            eps_params,
            eps_lifetimes,
            |ident| syn::parse_quote!(::epserde::deser::DeserType<'__epserde__desertype, #ident>),
        );
        if let Some(deser_pred) = subst_deser_predicate(&mut deser_subst, pred) {
            for deser_pred in bind_deser_lifetime(deser_pred) {
                for deser_where_clause in deser_where_clauses.iter_mut() {
                    deser_where_clause
                        .predicates
                        .push(WherePredicate::Type(deser_pred.clone()));
                }
            }
        }
    }
}

/// Substitutes the parameters in a predicate to be added to the where clauses
/// of the implementations in which the deserialization type appears, and
/// returns the resulting predicate if a substitution happened.
///
/// The resulting predicate is preceded by `for<'__epserde__desertype>` (see
/// [`bind_deser_lifetime`]), and in such a predicate the compiler accepts an
/// associated-type binding mentioning that lifetime only if the lifetime
/// occurs, outside of projections, in the bounded type or in the arguments of
/// the trait (E0582). The deserialization type of a parameter is a projection,
/// so a bound with a binding in which a parameter is substituted is acceptable
/// only if a lifetime parameter is substituted in one of those positions:
/// every other such bound is omitted. The bindings are those of the trait of
/// the bound, including the return type of `Fn(A) -> B`, which is the binding
/// of `Output`: a binding inside an argument of the trait (e.g., `T:
/// PartialEq<dyn Iterator<Item = U>>`) is part of the argument.
///
/// The implementations compile if the compiler can prove an omitted bound from
/// the other predicates. This happens, in particular, when the parameters
/// substituted in the binding are bound to be their own deserialization types
/// (`T: for<'a> Deser<Type<'a> = T>`), as the bound of the type then implies
/// the omitted one.
fn subst_deser_predicate<F: Fn(&syn::Ident) -> syn::Type>(
    subst: &mut ParamSubst<'_, F>,
    mut pred: PredicateType,
) -> Option<PredicateType> {
    let bounds = std::mem::take(&mut pred.bounds);
    let mut pred = subst.fold_predicate_type(pred);
    let lifetime_in_bounded_ty = subst.lifetime_replaced;
    let mut replaced = subst.replaced;
    for bound in bounds {
        subst.reset();
        let bound = subst.fold_bound(bound);
        if subst.replaced_in_binding && !lifetime_in_bounded_ty && !subst.lifetime_replaced {
            continue;
        }
        replaced |= subst.replaced;
        pred.bounds.push(bound);
    }
    (replaced && !pred.bounds.is_empty()).then_some(pred)
}

/// Makes a predicate hold for all values of the lifetime of the deserialization
/// type.
///
/// The predicate is preceded by `for<'__epserde__desertype>`. As Rust does not
/// permit a bound with its own lifetimes (e.g., `for<'a> Fn(&'a u8)`) in such a
/// predicate, each bound of this kind is moved to a separate predicate, whose
/// list of lifetimes contains those of the bound.
fn bind_deser_lifetime(mut pred: PredicateType) -> Vec<PredicateType> {
    pred.lifetimes
        .get_or_insert_with(|| syn::parse_quote!(for<>))
        .lifetimes
        .insert(0, syn::parse_quote!('__epserde__desertype));

    let (mut common, mut separate) = (vec![], vec![]);
    for mut bound in std::mem::take(&mut pred.bounds) {
        let lifetimes = match &mut bound {
            TypeParamBound::Trait(bound) => bound.lifetimes.take(),
            _ => None,
        };
        if let Some(lifetimes) = lifetimes {
            let mut pred = pred.clone();
            if let Some(pred_lifetimes) = &mut pred.lifetimes {
                pred_lifetimes.lifetimes.extend(lifetimes.lifetimes);
            }
            pred.bounds.push(bound);
            separate.push(pred);
        } else {
            common.push(bound);
        }
    }
    if !common.is_empty() {
        pred.bounds.extend(common);
        separate.insert(0, pred);
    }
    separate
}

/// Replaces type parameters with the result of `subst`, and lifetime parameters
/// with the lifetime of the deserialization type.
struct ParamSubst<'a, F: Fn(&syn::Ident) -> syn::Type> {
    params: &'a HashSet<&'a syn::Ident>,
    lifetimes: &'a HashSet<&'a syn::Lifetime>,
    subst: F,
    /// Whether at least a parameter has been replaced.
    replaced: bool,
    /// Whether the current position is inside an associated-type binding of
    /// the trait of the bound passed to [`fold_bound`](Self::fold_bound).
    in_binding: bool,
    /// Whether at least a parameter has been replaced in such a binding.
    replaced_in_binding: bool,
    /// Whether at least a lifetime parameter has been replaced outside of such
    /// bindings.
    lifetime_replaced: bool,
}

impl<'a, F: Fn(&syn::Ident) -> syn::Type> ParamSubst<'a, F> {
    fn new(
        params: &'a HashSet<&'a syn::Ident>,
        lifetimes: &'a HashSet<&'a syn::Lifetime>,
        subst: F,
    ) -> Self {
        Self {
            params,
            lifetimes,
            subst,
            replaced: false,
            in_binding: false,
            replaced_in_binding: false,
            lifetime_replaced: false,
        }
    }

    /// Forgets the replacements that have happened.
    fn reset(&mut self) {
        self.replaced = false;
        self.replaced_in_binding = false;
        self.lifetime_replaced = false;
    }

    /// Replaces the parameters in a bound, recording separately the
    /// replacements in the associated-type bindings of its trait, among which
    /// is the return type of `Fn(A) -> B`.
    fn fold_bound(&mut self, bound: TypeParamBound) -> TypeParamBound {
        let TypeParamBound::Trait(mut bound) = bound else {
            return self.fold_type_param_bound(bound);
        };
        for segment in &mut bound.path.segments {
            segment.arguments = match std::mem::take(&mut segment.arguments) {
                PathArguments::AngleBracketed(mut args) => {
                    args.args = args
                        .args
                        .into_iter()
                        .map(|arg| match arg {
                            GenericArgument::AssocType(binding) => {
                                self.in_binding = true;
                                let binding = self.fold_assoc_type(binding);
                                self.in_binding = false;
                                GenericArgument::AssocType(binding)
                            }
                            arg => self.fold_generic_argument(arg),
                        })
                        .collect();
                    PathArguments::AngleBracketed(args)
                }
                PathArguments::Parenthesized(mut args) => {
                    args.inputs = args
                        .inputs
                        .into_iter()
                        .map(|input| self.fold_type(input))
                        .collect();
                    self.in_binding = true;
                    args.output = self.fold_return_type(args.output);
                    self.in_binding = false;
                    PathArguments::Parenthesized(args)
                }
                PathArguments::None => PathArguments::None,
            };
        }
        TypeParamBound::Trait(bound)
    }

    /// Records the replacement of a type parameter, or of a lifetime parameter
    /// if `lifetime` is true, at the current position.
    fn record(&mut self, lifetime: bool) {
        self.replaced = true;
        if self.in_binding {
            self.replaced_in_binding = true;
        } else if lifetime {
            self.lifetime_replaced = true;
        }
    }
}

impl<F: Fn(&syn::Ident) -> syn::Type> Fold for ParamSubst<'_, F> {
    fn fold_lifetime(&mut self, lifetime: syn::Lifetime) -> syn::Lifetime {
        if self.lifetimes.contains(&lifetime) {
            self.record(true);
            syn::Lifetime::new("'__epserde__desertype", lifetime.span())
        } else {
            lifetime
        }
    }

    fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
        if let syn::Type::Path(syn::TypePath { qself: None, path }) = &ty {
            if let Some(ident) = path.get_ident() {
                if self.params.contains(ident) {
                    self.record(false);
                    return (self.subst)(ident);
                }
            }
        }
        fold::fold_type(self, ty)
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
    /// The where clause of the `Deser` implementation.
    pub(crate) deser: WhereClause,
    /// The where clause of the `DeserFullInner` implementation.
    pub(crate) deser_full: WhereClause,
    /// The where clause of the `DeserEpsInner` implementation.
    pub(crate) deser_eps: WhereClause,
}

/// Generates the bounds on the types of the fields of the where clauses of the
/// `SerInner`, `Deser`, `DeserFullInner`, and `DeserEpsInner`
/// implementations, thus propagating recursively (de)serializability. The
/// bounds are added to the where clause of the type.
///
/// `full_deser_fields[i]` is `true` when field `i` is full-copy (see
/// [`classify_field`]).
///
/// - serialization writes every field, so the `SerInner` implementation bounds
///   the type of every field with `SerInner`;
///
/// - full-copy deserialization reads every field in full, so the
///   `DeserFullInner` implementation bounds the type of every field with
///   `DeserFullInner`; as the implementation mentions no deserialization type,
///   the bound applies to ε-copy fields, too;
///
/// - ε-copy deserialization reads in full the full-copy fields, so the
///   `DeserEpsInner` implementation bounds their types with `DeserFullInner`;
///
/// - the slot of a full-copy field in the deserialization type is the type of
///   the field, so the `Deser` implementation needs no bound for it.
///
/// For ε-copy fields the field-type bound is suppressed in the `Deser` and
/// `DeserEpsInner` implementations: it would shadow the impl's
/// `Deser::Type<'_>` projection ([Rust issue #152409]), making the derived
/// `_deser_eps_inner` body fail to type-check. The per-parameter bounds emitted
/// by the caller are sufficient for Rust to resolve impls of wrappers whose
/// `Deser::Type<'_>` does not depend on whether `T` is zero-copy or deep-copy
/// (`Box<T>`, `Rc<T>`, `Arc<T>`, `Option<T>`, `Range<T>`).
///
/// For types whose `Deser::Type<'_>` does depend on it (`Vec<T>`, `Box<[T]>`,
/// `[T; N]`), the user must additionally bound `T: DeepCopy`, as required by the
/// ε-copy stability assertion (see [`gen_seq_deep_check`]).
///
/// [`classify_field`]: crate::epserde::classify::FieldClassification::classify_field
/// [`gen_seq_deep_check`]: crate::epserde::checks::gen_seq_deep_check
/// [Rust issue #152409]: https://github.com/rust-lang/rust/issues/152409
pub(crate) fn gen_ser_deser_where_clauses(
    where_clause: &WhereClause,
    field_types: &[&syn::Type],
    full_deser_fields: &[bool],
) -> WhereClauses {
    debug_assert_eq!(field_types.len(), full_deser_fields.len());
    let mut ser = where_clause.clone();
    let deser = where_clause.clone();
    let mut deser_full = where_clause.clone();
    let mut deser_eps = where_clause.clone();

    // The deserialization bounds on the type of an ε-copy field could be
    // replaced by one specifying the expected deserialization type, for<'a>
    // FieldType: Deser<Type<'a> = ...>, but then a wrong
    // substitution would be reported where the type is used, and not where it
    // is defined, and the types of the fields, possibly private, would be part
    // of the public where clause.
    for (ty, &is_full) in field_types.iter().zip(full_deser_fields) {
        // The deserialization bounds are located at the type of the field,
        // so that an error on a type that mentions no parameter, which is
        // reported where the type is defined, points at the field.
        let span = type_diag_span(ty);
        deser_full.predicates.push(syn::parse_quote_spanned!(span=>
            #ty: ::epserde::deser::DeserFullInner
        ));
        ser.predicates.push(syn::parse_quote!(
            #ty: ::epserde::ser::SerInner
        ));
        if is_full {
            deser_eps.predicates.push(syn::parse_quote_spanned!(span=>
                #ty: ::epserde::deser::DeserFullInner
            ));
        }
    }

    WhereClauses {
        ser,
        deser,
        deser_full,
        deser_eps,
    }
}
