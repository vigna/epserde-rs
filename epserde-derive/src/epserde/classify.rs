/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Classification of fields and type parameters into ε-copy and full-copy.

use std::collections::{HashMap, HashSet};

use super::EpserdeContext;
use crate::utils::{lifetimes_in, type_diag_span};

/// Records into `out` every *replaceable parameter* of `type_params` that
/// occurs in `ty`.
///
/// A type parameter is *replaceable* when it occurs in `ty` in its bare form
/// (as a single-segment path with no arguments, i.e., `T` itself) found by
/// descending through the supported type constructors (generic arguments,
/// tuples, arrays, slices). It is not made replaceable by an occurrence nested
/// inside `PhantomData` nor by one occurring only in a projection such as
/// `T::Assoc` or `<T as Trait>::Assoc` (not a bare `T`). The name reflects that
/// such a parameter is a candidate for replacement by `SerType`/`DeserType`.
///
/// An occurrence inside a reference does not make a parameter replaceable,
/// either: ε-copy deserialization returns a reference to the serialized data,
/// which contains values of the original type, so the parameter must be left
/// verbatim. Such parameters are recorded into `ref_out`.
pub(crate) fn collect_repl_param_occs<'a>(
    ty: &syn::Type,
    type_params: &HashSet<&'a syn::Ident>,
    out: &mut HashSet<&'a syn::Ident>,
    ref_out: &mut HashSet<&'a syn::Ident>,
    inside_phantom: bool,
) {
    match ty {
        syn::Type::Path(syn::TypePath { path, .. }) => {
            if !inside_phantom
                && path.leading_colon.is_none()
                && path.segments.len() == 1
                && path.segments[0].arguments.is_empty()
            {
                let id = &path.segments[0].ident;
                if let Some(p) = type_params.get(id) {
                    out.insert(*p);
                    return;
                }
            }
            for segment in &path.segments {
                let segment_is_phantom = segment.ident == "PhantomData";
                if let syn::PathArguments::AngleBracketed(ab) = &segment.arguments {
                    let descend_inside_phantom = inside_phantom || segment_is_phantom;
                    for arg in &ab.args {
                        match arg {
                            syn::GenericArgument::Type(t) => {
                                collect_repl_param_occs(
                                    t,
                                    type_params,
                                    out,
                                    ref_out,
                                    descend_inside_phantom,
                                );
                            }
                            syn::GenericArgument::AssocType(a) => {
                                collect_repl_param_occs(
                                    &a.ty,
                                    type_params,
                                    out,
                                    ref_out,
                                    descend_inside_phantom,
                                );
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        syn::Type::Tuple(t) => {
            for e in &t.elems {
                collect_repl_param_occs(e, type_params, out, ref_out, inside_phantom);
            }
        }
        syn::Type::Array(a) => {
            collect_repl_param_occs(&a.elem, type_params, out, ref_out, inside_phantom)
        }
        syn::Type::Slice(s) => {
            collect_repl_param_occs(&s.elem, type_params, out, ref_out, inside_phantom)
        }
        syn::Type::Paren(p) => {
            collect_repl_param_occs(&p.elem, type_params, out, ref_out, inside_phantom)
        }
        syn::Type::Group(g) => {
            collect_repl_param_occs(&g.elem, type_params, out, ref_out, inside_phantom)
        }
        syn::Type::Reference(r) => {
            // The parameters occurring by themselves inside the reference,
            // and those inside a further reference
            let mut nested = HashSet::new();
            collect_repl_param_occs(&r.elem, type_params, ref_out, &mut nested, inside_phantom);
            ref_out.extend(nested);
        }
        _ => {}
    }
}

/// Returns true if `ty` contains a [replaceable] parameter from `type_params`.
/// Used to decide whether an unmarked field is ε-copy (a [replaceable]
/// parameter present) or full-copy (none: nothing to substitute).
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
pub(crate) fn has_repl_param(ty: &syn::Type, type_params: &HashSet<&syn::Ident>) -> bool {
    let mut out: HashSet<&syn::Ident> = HashSet::new();
    collect_repl_param_occs(ty, type_params, &mut out, &mut HashSet::new(), false);
    !out.is_empty()
}

/// Accumulators for the classification of the fields of a type, filled by one
/// call to [`classify_field`](Self::classify_field) per field and consumed by
/// [`gen_epserde_parts`].
///
/// [`gen_epserde_parts`]: crate::epserde::helpers::gen_epserde_parts
#[derive(Default)]
pub(crate) struct FieldClassification<'a> {
    /// The ε-copy parameters: the [replaceable] parameters of an ε-copy field
    /// that are not listed in `#[epserde(full_copy(...))]`. This is the
    /// `DeserType` substitution set, used directly.
    ///
    /// [replaceable]: collect_repl_param_occs
    pub(crate) eps_params: HashSet<&'a syn::Ident>,
    /// The full-copy parameters: the [replaceable] parameters of a field marked
    /// with `#[epserde(force_full_copy)]`, plus those listed in
    /// `#[epserde(full_copy(...))]` occurring in an unmarked field. Used for
    /// the ε/full conflict diagnostic; its union with
    /// [`eps_params`](Self::eps_params) is the `SerType` substitution set (all
    /// [replaceable] parameters).
    ///
    /// [replaceable]: collect_repl_param_occs
    pub(crate) full_params: HashSet<&'a syn::Ident>,
    /// The parameters occurring inside a reference in some field. They are
    /// full-copy, too, as the deserialization type leaves them verbatim, but
    /// they are not [replaceable], so they are recorded separately, and used
    /// only for the ε/full conflict diagnostic.
    ///
    /// [replaceable]: collect_repl_param_occs
    pub(crate) ref_params: HashSet<&'a syn::Ident>,
    /// All the [replaceable] parameters of an ε-copy field, including those
    /// listed in `#[epserde(full_copy(...))]`. For ε-copy fields the field-type
    /// bound is suppressed in the `Deser` and `DeserEpsInner`
    /// implementations (it would [shadow the `Deser::Type<'_>` projection]), so
    /// the caller emits explicit bounds for each of these: `T: Deser`
    /// and `T: DeserEpsInner` for the ε-copy ones, and `T: DeserFullInner`, in
    /// the `DeserEpsInner` implementation, for those listed in
    /// `#[epserde(full_copy(...))]`. Parameters of full-copy fields are instead
    /// covered by the bound on the type of the field, so they are not
    /// collected here.
    ///
    /// [shadow the `Deser::Type<'_>` projection]: https://github.com/rust-lang/rust/issues/152409
    /// [replaceable]: collect_repl_param_occs
    pub(crate) deser_inner_params: HashSet<&'a syn::Ident>,
    /// Maps each ε-copy parameter to the span of the first ε-copy field using
    /// it, so that a parameter that is also full-copy can have its conflict
    /// diagnostic point at that field.
    pub(crate) eps_field_spans: HashMap<&'a syn::Ident, proc_macro2::Span>,
    /// The replaceable parameters (ε-copy or listed in
    /// `#[epserde(full_copy(...))]`) occurring as a sequence element in an
    /// ε-copy field, each re-spanned to that field, so that the stability
    /// diagnostic points at the offending field.
    pub(crate) seq_deep_idents: Vec<syn::Ident>,
    /// The types of ε-copy fields that also contain a
    /// `#[epserde(full_copy(...))]`-pinned parameter. Such a field is sound
    /// only when its type holds the pinned parameter full-copy; the caller
    /// emits a [consistency assertion] for each, so a field that instead
    /// ε-copy deserializes the pinned parameter (e.g., `ControlFlow<F, E>`)
    /// gets a readable diagnostic rather than a raw type mismatch.
    ///
    /// [consistency assertion]: crate::epserde::checks::gen_full_copy_consistency_check
    pub(crate) full_copy_check_fields: Vec<&'a syn::Type>,
    /// The ε-copy lifetime parameters: the lifetime parameters of the type
    /// occurring in an ε-copy field. The deserialization type replaces them
    /// with its own lifetime.
    pub(crate) eps_lifetimes: HashSet<&'a syn::Lifetime>,
    /// The occurrences of a lifetime parameter of the type in a field marked
    /// with `#[epserde(force_full_copy)]`. Such a field has the same type in
    /// the deserialization type, so none of these can be
    /// an ε-copy lifetime parameter (see
    /// [`check_lifetimes`](Self::check_lifetimes)).
    pub(crate) full_lifetime_occs: Vec<syn::Lifetime>,
}

impl<'a> FieldClassification<'a> {
    /// Examines one field, recording its [replaceable] parameters into the
    /// accumulators, and returns whether the field is full-copy.
    ///
    /// A field is full-copy when it carries `#[epserde(force_full_copy)]`, or
    /// when its type mentions no lifetime parameter of the type and all its
    /// [replaceable] parameters are listed in `#[epserde(full_copy(...))]` (in
    /// particular, when it has none).
    ///
    /// The lifetime parameters occurring in an ε-copy field are recorded in
    /// [`eps_lifetimes`](Self::eps_lifetimes), and their occurrences in a field
    /// carrying `#[epserde(force_full_copy)]` in
    /// [`full_lifetime_occs`](Self::full_lifetime_occs).
    ///
    /// The walk matches against the type parameters in [`repl_params`], which
    /// excludes const parameters (never [replaceable]: a bare occurrence of a
    /// const parameter in a field type, e.g., as a forwarded generic argument,
    /// is indistinguishable from a type at the syntactic level, but must be
    /// left untouched by the substitution) as well as the parameters declared
    /// with the type-level `#[epserde(phantom(...))]` attribute, which are
    /// left completely untouched (no substitution, no bounds). The parameters
    /// in [`forced_params`] are pinned to full-copy deserialization by the
    /// type-level `#[epserde(full_copy(...))]` attribute.
    ///
    /// [`repl_params`]: EpserdeContext::repl_params
    /// [`forced_params`]: EpserdeContext::forced_params
    /// [replaceable]: collect_repl_param_occs
    pub(crate) fn classify_field(
        &mut self,
        ctx: &EpserdeContext<'a>,
        field_type: &'a syn::Type,
        force_full_copy_field: bool,
    ) -> bool {
        // The occurrences of the lifetime parameters of the type
        let field_lifetimes: Vec<(&'a syn::Lifetime, syn::Lifetime)> =
            lifetimes_in(quote::quote!(#field_type))
                .into_iter()
                .filter_map(|occ| {
                    let decl = ctx.lifetime_params.iter().find(|decl| ***decl == occ)?;
                    Some((*decl, occ))
                })
                .collect();

        let mut field_occ = HashSet::new();
        collect_repl_param_occs(
            field_type,
            &ctx.repl_params,
            &mut field_occ,
            &mut self.ref_params,
            false,
        );

        if force_full_copy_field {
            // The field is marked with force_full_copy, so all its parameters
            // are full-copy parameters.
            self.full_params.extend(&field_occ);
            self.full_lifetime_occs
                .extend(field_lifetimes.into_iter().map(|(_, occ)| occ));
            return true;
        }

        // Unmarked field: a parameter listed in full_copy(...) is full-copy,
        // and any other parameter is ε-copy. The field is full-copy if and only
        // if it has no ε-copy parameter and mentions no lifetime parameter.
        let mut has_eps = !field_lifetimes.is_empty();
        self.eps_lifetimes
            .extend(field_lifetimes.iter().map(|(decl, _)| *decl));
        let mut has_forced = false;
        for p in &field_occ {
            if ctx.forced_params.contains(p) {
                self.full_params.insert(*p);
                has_forced = true;
            } else {
                self.eps_params.insert(*p);
                self.eps_field_spans
                    .entry(*p)
                    .or_insert_with(|| type_diag_span(field_type));
                has_eps = true;
            }
        }

        if has_eps {
            // The field-type bound is suppressed for ε-copy fields in the
            // Deser and DeserEpsInner implementations, so each
            // parameter of this field, listed in full_copy(...) or not, needs
            // explicit bounds emitted by the caller.
            self.deser_inner_params.extend(&field_occ);
            let mut field_seq_deep = HashSet::new();
            collect_seq_forced_deep_params(
                field_type,
                &ctx.repl_params,
                &mut field_seq_deep,
                false,
            );
            push_seq_deep_idents(
                &field_seq_deep,
                type_diag_span(field_type),
                &mut self.seq_deep_idents,
            );

            // An ε-copy field that also pins a parameter to full-copy keeps
            // that parameter verbatim in its type in the DeserType, while the
            // field's own _deser_eps_inner may substitute it: the caller
            // asserts that the two agree.
            if has_forced {
                self.full_copy_check_fields.push(field_type);
            }
        }

        !has_eps
    }

    /// Returns an error for each occurrence of an ε-copy lifetime parameter in
    /// a field marked with `#[epserde(force_full_copy)]`.
    ///
    /// The deserialization type replaces an ε-copy lifetime parameter with its
    /// own lifetime, whereas a full-copy field has the same type in the
    /// deserialization type. The method must be called after all fields have been
    /// classified.
    pub(crate) fn check_lifetimes(&self) -> syn::Result<()> {
        let mut errors = self
            .full_lifetime_occs
            .iter()
            .filter(|occ| self.eps_lifetimes.contains(occ))
            .map(|occ| {
                syn::Error::new_spanned(
                    occ,
                    format!(
                        "lifetime `{occ}` occurs in an ε-copy field, so the deserialization type replaces it: it cannot occur in a field marked `force_full_copy`"
                    ),
                )
            });
        match errors.next() {
            None => Ok(()),
            Some(mut error) => {
                errors.for_each(|e| error.combine(e));
                Err(error)
            }
        }
    }
}

/// Records into `out` every type parameter that occurs as the direct element of
/// a literal `Vec<…>`, boxed/bare slice `[…]`, or array `[…; N]` anywhere
/// within `ty`. Such a parameter is forced to be deep-copy for ε-copy
/// stability: were it zero-copy, the containing sequence would ε-copy
/// deserialize to a slice reference, a type not expressible as the original
/// sequence.
///
/// An occurrence nested inside `PhantomData<…>` is ignored: a `PhantomData` is
/// zero-sized and never serialized, so it imposes no ε-copy-stability
/// requirement (mirroring [`collect_repl_param_occs`], which excludes phantom
/// occurrences from the [replaceable] set).
///
/// The walk does not descend into references, as [`collect_repl_param_occs`]:
/// a reference to a slice requires zero-copy elements, and its deserialization
/// type is a reference to a slice with the same elements.
///
/// [replaceable]: crate::epserde::classify::collect_repl_param_occs
fn collect_seq_forced_deep_params<'a>(
    ty: &syn::Type,
    type_params: &HashSet<&'a syn::Ident>,
    out: &mut HashSet<&'a syn::Ident>,
    inside_phantom: bool,
) {
    fn record_if_bare<'a>(
        ty: &syn::Type,
        type_params: &HashSet<&'a syn::Ident>,
        out: &mut HashSet<&'a syn::Ident>,
    ) {
        if let syn::Type::Path(syn::TypePath { qself: None, path }) = ty {
            if path.leading_colon.is_none()
                && path.segments.len() == 1
                && path.segments[0].arguments.is_empty()
            {
                let id = &path.segments[0].ident;
                if let Some(p) = type_params.get(id) {
                    out.insert(*p);
                }
            }
        }
    }

    match ty {
        syn::Type::Path(syn::TypePath { path, .. }) => {
            for segment in &path.segments {
                let segment_is_phantom = segment.ident == "PhantomData";
                if let syn::PathArguments::AngleBracketed(ab) = &segment.arguments {
                    let is_vec = segment.ident == "Vec";
                    let descend_inside_phantom = inside_phantom || segment_is_phantom;
                    for arg in &ab.args {
                        if let syn::GenericArgument::Type(t) = arg {
                            if is_vec && !descend_inside_phantom {
                                record_if_bare(t, type_params, out);
                            }
                            collect_seq_forced_deep_params(
                                t,
                                type_params,
                                out,
                                descend_inside_phantom,
                            );
                        }
                    }
                }
            }
        }
        syn::Type::Slice(s) => {
            if !inside_phantom {
                record_if_bare(&s.elem, type_params, out);
            }
            collect_seq_forced_deep_params(&s.elem, type_params, out, inside_phantom);
        }
        syn::Type::Array(a) => {
            if !inside_phantom {
                record_if_bare(&a.elem, type_params, out);
            }
            collect_seq_forced_deep_params(&a.elem, type_params, out, inside_phantom);
        }
        syn::Type::Tuple(t) => {
            for e in &t.elems {
                collect_seq_forced_deep_params(e, type_params, out, inside_phantom);
            }
        }
        syn::Type::Paren(p) => {
            collect_seq_forced_deep_params(&p.elem, type_params, out, inside_phantom)
        }
        syn::Type::Group(g) => {
            collect_seq_forced_deep_params(&g.elem, type_params, out, inside_phantom)
        }
        _ => {}
    }
}

/// Pushes each parameter in `params` into `out`, re-spanned to `span`, so that
/// the stability assertion generated from `out` points at the field that forces
/// the parameter to be deep-copy.
fn push_seq_deep_idents(
    params: &HashSet<&syn::Ident>,
    span: proc_macro2::Span,
    out: &mut Vec<syn::Ident>,
) {
    for p in params {
        let mut id = (*p).clone();
        id.set_span(span);
        out.push(id);
    }
}

/// Computes the conflict parameters, that is, the intersection of `eps_params`
/// (the ε-copy parameters) with `full_params` (the full-copy parameters), and
/// pushes each into `out`, re-spanned to the ε-copy field that uses it
/// (recorded in `eps_field_spans`), so the fixed-point diagnostic points at
/// that field.
///
/// The members of `full_params` listed in `#[epserde(full_copy(...))]` never
/// cause an output, as they are not in `eps_params`: the intersection contains
/// only ε-copy parameters that also occur in a full-copy field.
///
/// The function is used also for the conflicts with the parameters occurring
/// inside a reference, which are passed as `full_params`.
pub(crate) fn push_conflict_idents(
    eps_params: &HashSet<&syn::Ident>,
    full_params: &HashSet<&syn::Ident>,
    eps_field_spans: &HashMap<&syn::Ident, proc_macro2::Span>,
    out: &mut Vec<syn::Ident>,
) {
    for p in eps_params.intersection(full_params) {
        let mut id = (*p).clone();
        if let Some(span) = eps_field_spans.get(*p) {
            id.set_span(*span);
        }
        out.push(id);
    }
}
