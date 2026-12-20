/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generators for the compile-time checks injected into the derived impls.

use quote::quote;
use std::collections::HashSet;

use crate::utils::type_diag_span;

/// Generates the `IS_ZERO_COPY` associated-constant expression and the
/// operand of the could-be-zero-copy assertion emitted in deep-copy
/// `_ser_inner`, expanding the per-field conjunction only once.
///
/// The two expressions differ: `IS_ZERO_COPY` is `is_repr_c` AND-ed with the
/// conjunction of the fields `IS_ZERO_COPY`, while the assertion operand is
/// the fields conjunction alone, so that the could-be-zero-copy hint also
/// fires for types that are only missing `repr(C)`. When `is_repr_c` is true
/// the two coincide, so the assertion can reference the just-defined
/// constant; when it is false the constant is simply `false`.
pub(crate) fn gen_zero_copy_exprs(
    is_repr_c: bool,
    field_types: &[&syn::Type],
) -> (proc_macro2::TokenStream, proc_macro2::TokenStream) {
    let fields_conj = quote!(true #(&& <#field_types>::IS_ZERO_COPY)*);
    if is_repr_c {
        (
            fields_conj,
            quote!(<Self as ::epserde::ser::SerInner>::IS_ZERO_COPY),
        )
    } else {
        (quote!(false), fields_conj)
    }
}

/// Generates the fixed-point assertion injected at the top of
/// `_deser_eps_inner` when one or more type parameters are ε-copy yet are also
/// [replaceable] parameters of a field marked `#[epserde(force_full_copy)]`.
///
/// For each conflicting parameter the assertion requires the bound `<T as
/// Deser>::Type<'_>: EitherFullOrEpsCopy<T>`. The blanket impl
/// `impl<T> EitherFullOrEpsCopy<T> for T` makes the bound trivially hold when
/// `Deser::Type<'a> = T` (the fixed-point condition the user can supply through
/// `bound(deser = ...)`); otherwise the impl does not apply and the
/// `#[diagnostic::on_unimplemented]` message on `EitherFullOrEpsCopy` shows a
/// hint alongside rustc's slot-mismatch error.
///
/// Each ident in `conflict_params` is expected to be re-spanned to the ε-copy
/// field that forces the constraint (see [`push_conflict_idents`]), so that the
/// diagnostic points at that field rather than at the derive invocation. The
/// ε-copy field is chosen over the `#[epserde(force_full_copy)]` one because
/// the hint recommends adding `force_full_copy`, so underlining a field that
/// already has it would be contradictory.
///
/// Returns an empty token stream when there are no conflicts.
///
/// [`push_conflict_idents`]: super::classify::push_conflict_idents
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn gen_fixed_point_check(conflict_params: &[syn::Ident]) -> proc_macro2::TokenStream {
    if conflict_params.is_empty() {
        return quote!();
    }
    // The failing bound is on __Epserde__Slot (the deserialization type), not
    // on the bare parameter, so re-spanning the parameter alone leaves the
    // error on the derive invocation. Emitting each call with quote_spanned! at
    // the field span makes the whole call expression carry that span, so the
    // diagnostic points at the ε-copy field.
    let checks = conflict_params.iter().map(|param| {
        quote::quote_spanned! {param.span()=>
            __epserde__fixed__point__check::<
                #param,
                <#param as ::epserde::deser::Deser>::Type<'_>,
            >();
        }
    });
    quote! {
        fn __epserde__fixed__point__check<__Epserde__Outer, __Epserde__Slot: ?Sized>()
        where
            __Epserde__Slot: ::epserde::deser::EitherFullOrEpsCopy<__Epserde__Outer>,
        {}
        #(#checks)*
    }
}

/// Substitutes each ε-copy type parameter `P` of `eps_params` in a cloned type
/// with its deserialization type `::epserde::deser::DeserType<'lifetime, P>`,
/// and each ε-copy lifetime parameter with `'lifetime`, reproducing the slot
/// the derive forms for a field in `Self::Type<'lifetime>`.
///
/// The fold is total: it descends through every type constructor (via the
/// default [`syn::fold`] recursion), so the result matches exactly what the
/// compiler produces when instantiating the type's `DeserType`, including
/// occurrences inside [`PhantomData`] and qualified projections such as
/// `P::Assoc`. This exactness is what lets the consistency assertion built from
/// the result avoid false positives on a field that legitimately holds `P`
/// full-copy. Forced, phantom, and const parameters, and every other type, are
/// left verbatim.
///
/// [`PhantomData`]: https://doc.rust-lang.org/core/marker/struct.PhantomData.html
struct EpsParamSubst<'a> {
    eps_params: &'a HashSet<&'a syn::Ident>,
    eps_lifetimes: &'a HashSet<&'a syn::Lifetime>,
    lifetime: &'a syn::Lifetime,
}

impl syn::fold::Fold for EpsParamSubst<'_> {
    fn fold_lifetime(&mut self, lifetime: syn::Lifetime) -> syn::Lifetime {
        if self.eps_lifetimes.contains(&lifetime) {
            self.lifetime.clone()
        } else {
            lifetime
        }
    }

    fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
        if let syn::Type::Path(tp) = &ty {
            if tp.qself.is_none() && tp.path.leading_colon.is_none() {
                let first = &tp.path.segments[0];
                if first.arguments.is_empty() && self.eps_params.contains(&first.ident) {
                    let lt = self.lifetime;
                    let p = &first.ident;
                    let deser: syn::Type = syn::parse_quote!(::epserde::deser::DeserType<#lt, #p>);
                    if tp.path.segments.len() == 1 {
                        // Bare `P` becomes `DeserType<'lifetime, P>`.
                        return deser;
                    }
                    // Projection `P::Assoc[::…]` becomes `<DeserType<'lifetime,
                    // P>>::Assoc[::…]`, mirroring instantiation of the leading
                    // parameter.
                    let mut rest = tp.path.clone();
                    rest.segments = rest.segments.into_iter().skip(1).collect();
                    return syn::Type::Path(syn::TypePath {
                        qself: Some(syn::QSelf {
                            lt_token: Default::default(),
                            ty: Box::new(deser),
                            position: 0,
                            as_token: None,
                            gt_token: Default::default(),
                        }),
                        path: rest,
                    });
                }
            }
        }
        syn::fold::fold_type(self, ty)
    }
}

/// Generates the consistency assertion emitted, as a standalone item, for each
/// ε-copy field that carries a `#[epserde(full_copy(...))]`-pinned parameter
/// (collected in `check_fields`).
///
/// For each such field the assertion requires `<Field as
/// Deser>::Type<'_>: FullCopyConsistent<Slot>`, where `Slot` is the
/// field's slot in `Self::Type` (the field type with the ε-copy parameters
/// in `eps_params` and the ε-copy lifetime parameters in `eps_lifetimes`
/// substituted, and the pinned ones left verbatim, built by
/// [`EpsParamSubst`]). The blanket impl `impl<T> FullCopyConsistent<T> for T`
/// makes the bound hold exactly when the field's real deserialization type
/// coincides with the slot — so a field that genuinely holds the pinned
/// parameter full-copy is silent; otherwise, the
/// `#[diagnostic::on_unimplemented]` message on `FullCopyConsistent` surfaces
/// before rustc's raw errors.
///
/// The assertion is a free generic function inside a `const _` block, with the
/// generics of the type (`generics`) and the where clause of the
/// `DeserEpsInner` implementation (`deser_eps_where_clause`), to which it adds
/// the bound `P: Deser` for each pinned parameter `P` of an ε-copy field
/// (`pinned_params`). The derived implementations require a pinned parameter to
/// support full-copy deserialization only, so in their bodies the
/// deserialization type of a field that ε-copy deserializes the parameter
/// cannot even be named, and the error would be a bare unsatisfied bound on the
/// parameter; under the additional assumption the two types can be compared.
/// Being a standalone item preceding the implementations, its hint is reported
/// before their errors.
///
/// Each call is emitted with `quote_spanned!` at the field span so the
/// diagnostic points at the offending field. `lifetime` is the name of the
/// lifetime of the function, shared by both type arguments.
///
/// Returns an empty token stream when there are no such fields.
pub(crate) fn gen_full_copy_consistency_check(
    check_fields: &[&syn::Type],
    eps_params: &HashSet<&syn::Ident>,
    eps_lifetimes: &HashSet<&syn::Lifetime>,
    lifetime: &syn::Lifetime,
    generics: &syn::Generics,
    deser_eps_where_clause: &syn::WhereClause,
    pinned_params: &[&syn::Ident],
) -> proc_macro2::TokenStream {
    if check_fields.is_empty() {
        return quote!();
    }
    let checks = check_fields.iter().map(|field_ty| {
        let mut subst = EpsParamSubst {
            eps_params,
            eps_lifetimes,
            lifetime,
        };
        let slot_ty = syn::fold::Fold::fold_type(&mut subst, (*field_ty).clone());
        quote::quote_spanned! {type_diag_span(field_ty)=>
            __epserde__full__copy__consistency::<
                <#field_ty as ::epserde::deser::Deser>::Type<#lifetime>,
                #slot_ty,
            >();
        }
    });
    // The generics of the type, preceded by the lifetime of the
    // deserialization type; the implementation generics carry no defaults,
    // which functions do not accept.
    let mut generics = generics.clone();
    generics.params.insert(0, syn::parse_quote!(#lifetime));
    let (generics_for_impl, _, _) = generics.split_for_impl();
    let mut where_clause = deser_eps_where_clause.clone();
    for ident in pinned_params {
        where_clause.predicates.push(syn::parse_quote!(
            #ident: ::epserde::deser::Deser
        ));
    }
    quote! {
        const _: () = {
            // The bounds of the parameters of the type are in the generics,
            // and those of the implementation in the where clause
            #[allow(clippy::multiple_bound_locations)]
            fn __epserde__full__copy__consistency__assert #generics_for_impl () #where_clause {
                fn __epserde__full__copy__consistency<__Epserde__A: ?Sized, __Epserde__B: ?Sized>()
                where
                    __Epserde__A: ::epserde::deser::FullCopyConsistent<__Epserde__B>,
                {}
                #(#checks)*
            }
        };
    }
}

/// Generates the ε-copy stability assertion emitted, as a standalone item, for
/// each type parameter that occurs as the direct element of a literal `Vec<…>`,
/// boxed slice, or array in an ε-copy field.
///
/// The assertion requires `T: DeepCopyInSeq`; the blanket impl holds as soon as
/// the user bounds `T: DeepCopy`, so the check is silent for well-formed types
/// and surfaces the `#[diagnostic::on_unimplemented]` hint on `DeepCopyInSeq`
/// otherwise. It is emitted as a free generic function inside a `const _` block
/// carrying the type's own generics and where clause. The where clauses of the
/// implementations contain the missing bound (see [`gen_epserde_parts`]), so
/// the hint is the only error.
///
/// Returns an empty token stream when there are no such parameters.
///
/// [`gen_epserde_parts`]: crate::epserde::helpers::gen_epserde_parts
pub(crate) fn gen_seq_deep_check(
    seq_deep_idents: &[syn::Ident],
    generics_for_impl: &syn::ImplGenerics,
    where_clause: &syn::WhereClause,
) -> proc_macro2::TokenStream {
    if seq_deep_idents.is_empty() {
        return quote!();
    }
    let generics_for_impl = respan_to_derive(quote!(#generics_for_impl));
    quote! {
        const _: () = {
            fn __epserde__seq__deep__assert #generics_for_impl () #where_clause {
                fn __epserde__check<__Epserde__SeqElem: ::epserde::deser::DeepCopyInSeq>() {}
                #(
                    __epserde__check::<#seq_deep_idents>();
                )*
            }
        };
    }
}

/// Gives the tokens of the generics of a type the span of the derive macro.
///
/// When a bound is not satisfied the compiler suggests to add it to the generics
/// of the item containing the error, which is misleading if the trait is hidden.
/// The suggestion is omitted if it would change code generated by a derive
/// macro.
///
/// Names of types and of generic parameters are resolved in the same way with
/// both spans, with the exception of `$crate`, which is left untouched.
fn respan_to_derive(tokens: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    tokens
        .into_iter()
        .map(|mut token| {
            match &mut token {
                proc_macro2::TokenTree::Group(group) => {
                    let mut respanned = proc_macro2::Group::new(
                        group.delimiter(),
                        respan_to_derive(group.stream()),
                    );
                    respanned.set_span(proc_macro2::Span::call_site());
                    *group = respanned;
                }
                proc_macro2::TokenTree::Ident(ident) if *ident == "$crate" => {}
                _ => token.set_span(proc_macro2::Span::call_site()),
            }
            token
        })
        .collect()
}
