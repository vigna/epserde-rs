/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generators for the compile-time checks injected into the derived impls.

use quote::quote;

use super::EpserdeContext;
use super::helpers::gen_field_match;
use crate::utils::type_diag_span;

/// Generates the fixed-point assertion injected at the top of
/// `_deser_eps_inner` when one or more type parameters are ε-copy yet are also
/// [replaceable] parameters of a field marked `#[epserde(force_full_copy)]`.
///
/// For each conflicting parameter the assertion requires the bound `<T as
/// Deser>::Type<'_>: EitherFullOrEpsCopy<T>`. The blanket impl
/// `impl<T> EitherFullOrEpsCopy<T> for T` makes the bound trivially hold when
/// `Deser::Type<'a> = T` (the fixed-point condition the user can supply with a
/// bound of the type or through `bound(deser = ...)`); otherwise the impl does
/// not apply and the
/// `#[diagnostic::on_unimplemented]` message on `EitherFullOrEpsCopy` shows a
/// hint alongside rustc's type-mismatch error.
///
/// Each ident in `conflict_params` is expected to be re-spanned to the ε-copy
/// field that forces the constraint (see [`push_conflict_idents`]), so that the
/// diagnostic points at that field rather than at the derive invocation. The
/// ε-copy field is chosen over the `#[epserde(force_full_copy)]` one because
/// the hint recommends adding `force_full_copy`, so underlining a field that
/// already has it would be contradictory.
///
/// The parameters in `ref_conflict_params` are ε-copy, but they occur also
/// inside a reference, where the deserialization type leaves them verbatim. The
/// assertion is the same, but it uses the trait `EitherInRefOrEpsCopy`, whose
/// message suggests the remedies for this case.
///
/// Returns an empty token stream when there are no conflicts.
///
/// [`push_conflict_idents`]: super::classify::push_conflict_idents
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn gen_fixed_point_check(
    conflict_params: &[syn::Ident],
    ref_conflict_params: &[syn::Ident],
) -> proc_macro2::TokenStream {
    // The failing bound is on __Epserde__Deser (the deserialization type), not
    // on the bare parameter, so re-spanning the parameter alone leaves the
    // error on the derive invocation. Emitting each call with quote_spanned! at
    // the field span makes the whole call expression carry that span, so the
    // diagnostic points at the ε-copy field.
    let gen_check = |params: &[syn::Ident],
                     check: proc_macro2::TokenStream,
                     marker: proc_macro2::TokenStream| {
        if params.is_empty() {
            return quote!();
        }
        let calls = params.iter().map(|param| {
            quote::quote_spanned! {param.span()=>
                #check::<
                    #param,
                    <#param as ::epserde::deser::Deser>::Type<'_>,
                >();
            }
        });
        quote! {
            fn #check<__Epserde__Outer, __Epserde__Deser: ?Sized>()
            where
                __Epserde__Deser: ::epserde::deser::#marker<__Epserde__Outer>,
            {}
            #(#calls)*
        }
    };
    let field_check = gen_check(
        conflict_params,
        quote!(__epserde__fixed__point__check),
        quote!(EitherFullOrEpsCopy),
    );
    let ref_check = gen_check(
        ref_conflict_params,
        quote!(__epserde__ref__param__check),
        quote!(EitherInRefOrEpsCopy),
    );
    quote! {
        #field_check
        #ref_check
    }
}

/// Generates the consistency assertion emitted, as a standalone item, for each
/// ε-copy field that carries a `#[epserde(full_copy(...))]`-pinned parameter
/// (collected in `check_fields`).
///
/// For each such field the assertion requires `F: FullCopyConsistent<<Field
/// as Deser>::Type<'_>>`, where `F` is the type of the field in the
/// deserialization type, in which the ε-copy parameters are substituted, and
/// the pinned ones are left verbatim. The type `F` is provided by the
/// compiler, as the fields are bound by matching an instance of the
/// deserialization type (see [`gen_field_match`]): it might contain projections
/// (e.g., `T::Assoc`) that the macro cannot express after substituting the
/// parameter. The blanket impl `impl<T> FullCopyConsistent<T> for T`
/// makes the bound hold exactly when the field's real deserialization type
/// coincides with `F` — so a field that genuinely holds the pinned
/// parameter full-copy is silent; otherwise, the
/// `#[diagnostic::on_unimplemented]` message on `FullCopyConsistent` surfaces
/// before rustc's raw errors.
///
/// The assertion is a free generic function inside a `const _` block, with the
/// generics of the type and the where clause of the
/// `DeserEpsInner` implementation (`deser_eps_where_clause`), to which it adds
/// the bound `P: Deser` for each pinned parameter `P` of an ε-copy field
/// (`pinned_params`). The derived implementations require only that a pinned
/// parameter support full-copy deserialization, so in their bodies the
/// deserialization type of a field that ε-copy deserializes the parameter
/// cannot even be named, and the error would be a bare unsatisfied bound on the
/// parameter; under the additional assumption the two types can be compared.
/// Being a standalone item preceding the implementations, its hint is reported
/// before their errors.
///
/// Each call is emitted with `quote_spanned!` at the field span so the
/// diagnostic points at the offending field.
///
/// Returns an empty token stream when there are no such fields.
pub(crate) fn gen_full_copy_consistency_check(
    ctx: &EpserdeContext,
    check_fields: &[&syn::Type],
    deser_eps_where_clause: &syn::WhereClause,
    pinned_params: &[&syn::Ident],
) -> proc_macro2::TokenStream {
    if check_fields.is_empty() {
        return quote!();
    }
    let name = &ctx.derive_input.ident;
    let generics_for_type = &ctx.generics_for_type;
    let check = gen_field_match(
        ctx,
        &quote!(&mut <#name #generics_for_type as ::epserde::deser::Deser>::Type<'__epserde__deser__eps>),
        |ty, binding| {
            if !check_fields
                .iter()
                .any(|field_ty| std::ptr::eq(*field_ty, ty))
            {
                return quote!(let _ = #binding;);
            }
            let field_type = quote::format_ident!(
                "__epserde__field__type",
                span = proc_macro2::Span::mixed_site()
            );
            quote::quote_spanned! {type_diag_span(ty)=>
                let #field_type = ::epserde::deser::__field_type(#binding);
                __epserde__full__copy__consistency::<
                    _,
                    <#ty as ::epserde::deser::Deser>::Type<'__epserde__deser__eps>,
                >(#field_type);
            }
        },
    );
    // The generics of the type, preceded by the lifetime of the
    // deserialization type; the implementation generics carry no defaults,
    // which functions do not accept.
    let mut generics = ctx.derive_input.generics.clone();
    generics
        .params
        .insert(0, syn::parse_quote!('__epserde__deser__eps));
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
                fn __epserde__full__copy__consistency<__Epserde__Deser, __Epserde__Field>(
                    _: ::core::marker::PhantomData<fn(__Epserde__Deser) -> __Epserde__Deser>,
                )
                where
                    __Epserde__Deser: ::epserde::deser::FullCopyConsistent<__Epserde__Field>,
                {}
                #check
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
/// When a bound is not satisfied the compiler suggests to add it to the
/// generics of the item containing the error, which is misleading if the trait
/// is hidden. The suggestion is omitted if it would change code generated by a
/// derive macro.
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
