# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

**ε-serde** is an ε-copy (almost zero-copy) serialization/deserialization framework for Rust. It minimizes allocation during deserialization by allowing references directly into serialized data, providing near-instant deserialization. The workspace contains two crates:

- **`epserde`**: Main library (edition 2024, MSRV 1.85)
- **`epserde-derive`**: Procedural macros (`#[derive(Epserde)]` and `#[derive(TypeInfo)]`)

## Build & Test Commands

```bash
# Build
cargo build --all-features

# Lint (CI runs both)
cargo fmt -- --check
cargo clippy

# Run tests (excludes compile-fail trybuild tests)
cargo test -- --skip fail

# Run compile-fail tests only
cargo test fail

# Run also the compile-fail tests in tests/fail/mem_dbg, as CI does
cargo test --test fail --features mem_dbg

# Regenerate compile-fail .stderr (use the current stable toolchain — see note below)
TRYBUILD=overwrite cargo test --test fail --features mem_dbg

# Run a single test
cargo test test_name -- --skip fail

# Run all examples
cd epserde && for f in examples/*.rs; do cargo run --example "$(basename "${f%.rs}")"; done

# Fuzz checked deserialization (needs cargo-fuzz and nightly; cargo-fuzz
# replaces build.rustflags with its own RUSTFLAGS, appending the environment's)
# (new inputs go to the ignored fuzz/corpus/checked; the committed minimized
# corpus tests/fuzz/corpus seeds the run)
cd epserde && RUSTFLAGS="-C target-cpu=native" cargo +nightly fuzz run checked fuzz/corpus/checked tests/fuzz/corpus -- -max_total_time=300

# Refresh the committed corpus after fuzzing (or after changing the fuzzed types;
# new files need git add -f, as the directory is in .gitignore)
cd epserde && cp fuzz/corpus/checked/* tests/fuzz/corpus/ && cargo +nightly fuzz cmin checked tests/fuzz/corpus
```

The fuzz crate `epserde/fuzz` is standalone (its own `[workspace]`, not published); the code of its target is the module `epserde/tests/fuzz/mod.rs`, which the target includes via `#[path]` and `tests/test_checked_mutations.rs` declares as `mod fuzz`, so that the published crate (which excludes the nested fuzz package) contains everything its tests need. `tests/test_checked_mutations.rs` replays the committed corpus `tests/fuzz/corpus` (skipped under Miri, where an input can take a minute: Miri runs 3 pseudorandom mutations instead, about 25 s under Tree Borrows; the cost per input varies tenfold, and 8 inputs took over 3 minutes), and the CI job `fuzz` fuzzes for two minutes seeded with it. The corpus depends on the fuzzed types and on the pointer width (it was generated on 64 bits): regenerate it when the types change. It depends on the paths of the types, too, so the name of the test target is `checked` (see `epserde/Cargo.toml`), as that of the fuzz target: run it with `cargo test --test checked`.

Checked deserialization allocates memory proportional to the input: every vector (zero-copy or deep-copy) preallocates at most the maximum between 64 KiB and the hidden `ReadWithPos::__remaining_hint()` (the rest of a slice, or the file length in `load_full`), and grows as elements are read beyond it. The hint is never a reason to reject input (FIFOs and procfs files report length 0). Hand-written code creating a backend while deserializing (e.g., `Framed` in `tests/test_checked.rs`) must use `ReadWithPos::slice_in_mode`/`reader_in_mode`, which return a backend in the mode of their receiver.

CI tests against Rust 1.85.0, stable, beta, and nightly, with three feature combinations: default, `--no-default-features --features 'derive'`, and `--all-features`. With Rust 1.85.0 `tests/test_checked.rs` yields three warnings about type aliases used only in constant items, which newer compilers do not report.

**Compile-fail (`trybuild`) tests run on only one CI job — the `build` matrix entry with `rust: stable` and default features (it adds the feature `mem_dbg`, which `tests/fail/mem_dbg` requires)** (every other entry, plus `build-i686`, passes `--skip fail`). The committed `tests/fail/*.stderr` snapshots are tied to the compiler's diagnostic rendering, which changes between toolchains (e.g. 1.85.0 abbreviates long type arguments with `...` in some labels where newer rustc prints them in full). They must therefore match the **current stable** compiler — the one a developer runs `cargo test` with — so regenerate them with the default toolchain, never an old pinned one. The MSRV/`i686` job deliberately skips these tests for this reason. The rendering of these particular diagnostics is architecture-independent.

## Architecture

### Core Type System

The framework classifies types into two categories via the `CopyType` trait:

- **`ZeroCopy`** (`type Copy = Zero`): Fixed-layout types with no references. Must be `#[repr(C)]`. Serialized/deserialized as raw bytes. Marked with `#[epserde(zero_copy)]`. `ZeroCopy` is an unsafe trait without a blanket implementation (`CopyType` is safe: declaring `type Copy = Zero` has no effect by itself, as all code handling zero-copy data is bounded by `ZeroCopy`; `tests/fail/zero_copy_without_impl.rs`), with four required items: `ANY_BITS`/`is_valid_bits` (validation of bit patterns) and `NO_PADDING_BYTES`/`clear_padding_bytes` (padding). It is implemented by hand for the standard zero-copy types (the crate-private macros `any_bits!` and `no_padding_bytes!` of `traits/copy_type.rs` define the items of types without invalid bit patterns and without padding) and by the derive, whose implementation has the where clause `F: ZeroCopy` for the type `F` of every field, the predicates of `bound(ser)` and `bound(deser)`, and `Self: Copy + 'static` (which depend on the parameters, not on the types of the fields: e.g., a parameter occurring in a `PhantomData` only), so that the supertraits hold. `BuildHasherDefault` is deep-copy, as it is not `Copy`.
- **`DeepCopy`** (`type Copy = Deep`): Types requiring recursive field-by-field processing. Marked with `#[epserde(deep_copy)]`.

This distinction drives specialization throughout the crate via `SerHelper<Zero>`/`SerHelper<Deep>` and `DeserHelper<Zero>`/`DeserHelper<Deep>` (sealed trait pattern).

### Trait Hierarchy

**Serialization** (`ser/`):
- `Serialize` — user-facing (provides `serialize()`, `store()`)
- `SerInner` — derived/implemented (has `SerType` associated type for type normalization/erasure, `_ser_inner()`)

**Deserialization** (`deser/`):
- `DeserializeFull` (`deserialize_full`, `load_full`) and `DeserializeEps` (`deserialize_eps`, `read_mem`, `load_mem`, `read_mmap`, `load_mmap`, `mmap`), each method with its `_unchecked` form — user-facing, one for each kind of deserialization: all methods are provided, and the only implementations are the empty blanket ones for `T: DeserFullInner + SerInner<SerType: TypeHash + AlignHash>` and `T: DeserEpsInner + SerInner<...>`, so no code can replace a method; every method checks the header with `check_header::<Self>`, directly or through `deserialize_full_unchecked`, `deserialize_eps`, or `deserialize_eps_unchecked`. `Deserialize: DeserializeFull + DeserializeEps` has no methods: it is the bound for code needing both kinds, and carries the documentation of deserialization as a whole. A type supporting one kind only implements the corresponding traits only (`tests/test_deser_kinds.rs`; the compile-fail tests `eps_only_full`, `full_only_eps`, `kind_in_vec`). Intra-doc links and docs.rs URLs to methods must name the trait that defines them (`DeserializeEps::deserialize_eps`, `trait.DeserializeEps.html#method...`): rustdoc does not resolve them through `Deserialize`
- `Deser` — derived/implemented: the associated type `Type<'a>` for the lifetime-dependent deserialized form, and the method `__check_covariance` (implemented with `check_covariance!`/`unsafe_assume_covariance!`). It is the bound of `MemCase<S>`, the target of the alias `deser::DeserType<'a, T>`, and the only ε-serde trait implemented by `Owned<T>` (so an owned instance can be encased, but `Owned` cannot be serialized or deserialized: `tests/fail/owned_deserialize.rs`). An associated type of a supertrait cannot be named through the subtrait, so code and bounds write `<T as Deser>::Type<'a>` and `Deser<Type<'a> = ...>`
- `DeserFullInner: Sized` (`_deser_full_inner()`) and `DeserEpsInner: Deser` (`_deser_eps_inner()` and `EPS_ALIGN_OF`) — derived/implemented, one for each kind. Standard types implement each trait under the bounds that trait needs (e.g., `Option<T>: DeserEpsInner` if `T: DeserEpsInner`), so support for a kind propagates from the type arguments. Sequences (`Vec<T>`, `Box<[T]>`, arrays) select the zero-copy or deep-copy code through three helper traits with a `CopySelector` parameter: `DeserHelper<C>` (the deserialization type), `DeserFullHelper<C>`, and `DeserEpsHelper<C>: DeserHelper<C>`, each implemented once for `Zero` (`T: ZeroCopy`) and once for `Deep` (`T: DeepCopy` plus the inner trait of the kind). `ZeroCopy` has both `DeserFullInner` and `DeserEpsInner` as supertraits. The derive emits `Deser`, `DeserFullInner`, and `DeserEpsInner`, each with its own where clause (`EpserdeParts::{has_deser_type,deser_full,deser_eps}_where_clause`, built by `gen_ser_deser_where_clauses` and `gen_epserde_parts`), so a derived type supports the kinds of its fields (`Pair<EpsOnly>` in `tests/test_deser_kinds.rs`): `DeserFullInner` has `F: DeserFullInner` for the type `F` of every field (ε-copy fields included: the implementation mentions no deserialization type, so Rust issue #152409 does not apply); `Deser` has `T: Deser` for every ε-copy parameter, the bounds transplanted on `DeserType<'a, T>`, and the predicates of `bound(deser = "...")`; `DeserEpsInner` has `T: DeserEpsInner` for every ε-copy parameter, `T: DeserFullInner` for every parameter listed in `full_copy(...)` occurring in an ε-copy field, `F: DeserFullInner` for the type of every full-copy field, the transplanted bounds, and the predicates of `bound(deser = "...")`. For a zero-copy type the three clauses coincide (`F: ZeroCopy` for every field, plus `bound(deser)`). `__check_covariance` checks the covariance of the types of the ε-copy fields only, as the slot of a full-copy field is the type of the field (but for `PhantomData` fields, whose variance is ignored): this fact is checked by the compiler in the generated closure built by `gen_slot_check`, which matches a mutable reference to an instance of the deserialization type and compares the type of each slot (exactly, lifetimes included) with the type of the field or its deserialization type, as the code building the instance coerces the values, and a slot with a projection (`T::Assoc`) might be another, not covariant type (`tests/fail/covariance_{projection,alias}.rs`). The `FullCopyConsistent` assertion is a standalone function in a `const _` block preceding the implementations (as `DeepCopyInSeq`), with the where clause of `DeserEpsInner` plus `P: Deser` for every pinned parameter `P`: in the implementations a pinned parameter has no deserialization type, so the deserialization type of a field ε-copy deserializing it cannot be named there, and the error would be a bare `P` has no deserialization type (which still follows the hint: `tests/fail/full_copy_eps_in_field.stderr`). The `DeepCopyInSeq` assertion of a parameter `T` (`gen_seq_deep_check`) is the only error when the bound `T: DeepCopy` is missing, as `gen_epserde_parts` adds the bound to the where clauses of the four implementations, so their bodies compile (unless `T` is declared with a bound named `DeepCopy`, so nothing changes for correct types, or `ZeroCopy`, which would contradict it); the generics of the assertion have the span of the derive macro (`respan_to_derive`), or rustc would suggest a bound on the hidden trait. A field type without parameters not supporting full-copy deserialization is an E0277 where the type is defined (`tests/fail/eps_only_concrete_field.rs`). Recursive types are not supported (the derived `TypeHash`/`AlignHash` have the same cycle through the bounds on the field types). `DeserEpsInner` has the required constant `EPS_ALIGN_OF`, a power of two sufficient as alignment for ε-copy deserialization: one for primitive types, which are copied; the maximum between `align_of` and `PadTo::PAD_TO` for the other zero-copy types, which are referenced; the same maximum on the element type for sequences of zero-copy elements, through `DeserEpsHelper::EPS_ALIGN_OF` (so never use `T::EPS_ALIGN_OF` for data referenced as `&[T]`); the maximum of the values of the ε-copy fields or of the elements for the other deep-copy types (whose own `align_of` is irrelevant, as it does not concern the serialized data; full-copy fields are copied, so they impose no alignment: all the code moves past the padding with `ReadWithPos::skip_padding`, which never tests the address; the only test of the address is in `eps_values`, which returns `AlignmentError` if it is not a multiple of `align_of`, just before creating the reference. Thus, where `PAD_TO` is larger than `align_of`, e.g., for `u64` on 32-bit x86, `EPS_ALIGN_OF` is sufficient but not necessary); wrappers forward to the content. The constants are maxima computed with the hidden `deser::__max_align`, as the methods of `Ord` are not usable in constant expressions; `PadTo::PAD_TO` is a constant, too. The methods loading data into memory use it, and assert in a constant block that it is a power of two (an error of `cargo build`, tested by a pair of doctests of `checked::CompileChecks`): `MemBackend::Memory` contains an `AlignedMemory` (`deser/aligned_memory.rs`), which is allocated with that alignment and stores its layout; mappings are aligned to the page size, so for larger alignments the data is stored at an offset inside a slightly larger region)

**Mode of a backend**: a deserialization backend is in checked or in unchecked mode, and the mode is part of its type, as a const parameter: `SliceWithPos<'a, const CHECKED: bool = true>` and `ReaderWithPos<'a, F, const CHECKED: bool = true>`; `ReadWithPos` has the associated constant `CHECKED`, whose documentation describes the modes. The mode must be a parameter of the backend, and not of the inner methods, or safe code could choose unchecked mode. `new` creates a backend in checked mode, the unsafe `new_unchecked` one in unchecked mode, and the crate-private `in_mode` one in any mode (the reader one takes the length hint): `in_mode` must remain private, as with it safe code could create an unchecked backend without any promise, and for the same reason `ReadWithPos` is sealed, and the methods creating a backend in the same mode (`slice_in_mode`, `reader_in_mode`) take the original backend as receiver. They return the generic associated types `SliceBackend<'b>` and `ReaderBackend<'b, F>`, as an associated constant cannot be a const argument in a signature (`SliceWithPos<'b, { Self::CHECKED }>` is not stable Rust), and a method of a trait returning `impl ReadWithPos` would borrow its receiver. The sealing trait is `deser::read::sealed::SealedBackend` (`tests/fail/read_with_pos_sealed.rs`). There is no method returning the mode: the type of the backend is a named parameter of `_deser_full_inner<B: ReadWithPos>(backend: &mut B)`, of the method of `DeserFullHelper`, and of the helpers for full-copy deserialization, so code writes `B::CHECKED` (or `CHECKED` in ε-copy code), and the code for a mode contains no test and nothing of the other mode. An implementation for a type with a parameter `B` must use another name for that of the method (E0403), so the derive uses `__Epserde__Backend` (`test_parameter_names` in `tests/test_hygiene.rs`). The inner methods (`_ser_inner`, `_deser_full_inner`, `_deser_eps_inner<'a, const CHECKED: bool>(backend: &mut SliceWithPos<'a, CHECKED>)`, and those of the helper traits), `WriteWithNames::write`, and the helpers of `ser::helpers` and `deser::helpers` are safe functions: in checked mode the code validates what it reads before any unsafe operation, and in unchecked mode it relies on the promise made by whoever invoked `new_unchecked` or a `*_unchecked` method. The promise is stated once, in the section "Safety" of the documentation of `Deserialize`, which the unchecked methods, the two constructors, and `ReadWithPos::CHECKED` link. The helpers of `deser::helpers` for ε-copy deserialization have the const parameter, too, so a turbofish must give both arguments (`deser_eps_zero::<T, CHECKED>`; `_` in place of a const argument requires Rust 1.89), or be omitted. Every `unsafe` block in deserialization code must have a comment stating which of the two facts makes it sound (the validation just performed in checked mode, or the promise of the unchecked backend); an unsafe operation for which neither holds is a bug. `tests/test_mode.rs` tests the modes.

The user-facing methods without suffix are safe: those of `Serialize` (`serialize`, `serialize_with_schema`, `store`: serialization has nothing to validate, so it has safe methods only) and the checked deserialization methods (`deserialize_full`, `load_full`, `deserialize_eps`, `read_mem`, `load_mem`, `read_mmap`, `load_mmap`; `mmap` is unsafe, as the file must not be modified while it is mapped). Each deserialization method has an unsafe `*_unchecked` form. No method name ends with `_checked`, and there is no deprecated item. `Serialize`, as the deserialization traits, has provided methods only and an empty blanket implementation (for `T: SerInner<SerType: TypeHash + AlignHash>`), so no code can replace a method; `ser_on_field_write` is a private function of `ser/mod.rs`. All user-facing methods (safe and unchecked) return `anyhow::Result`, on purpose: the error contains a stack trace, which users want, also when they do not use `anyhow` (e.g., they return `Box<dyn Error>`); so `anyhow` is a deliberate part of the public API, not a leftover. The inner methods, the helpers, and the backends return `ser::Result`/`deser::Result`, so the trace starts at the user-facing method. The errors are recovered with `downcast_ref` (`tests/test_errors.rs`; the loading methods can return errors of other types, too, such as those of `mmap-rs`); tests matching on the error use `typed` of `tests/common/errors.rs`. All safe methods evaluate `SerInner::ASSERTIONS` in a constant block. The documentation (of traits, modules, examples) is written in terms of the safe methods, which come first in the source, as rustdoc follows its order; the unchecked ones are introduced once, afterwards, and their documentation refers to that of the safe ones. For a name of 0.13 ending with `_checked` the compiler suggests the unsafe method with the most similar name, which is why the migration table of `CHANGELOG.md` exists.

**Type identity** (`traits/`):
- `TypeHash`, `AlignHash` — compute hashes for type/alignment validation during deserialization; `PadTo` — the power-of-two boundary serialized zero-copy data is padded to (size-based for primitives; distinct from `align_of`, which governs reference validity)

### MemCase & Backends

`MemCase<T>` couples a deserialized instance with its memory backend (`MemBackend`, which is crate-private, as its variants depend on the features and contain types of other crates: `tests/fail/mem_backend_private.rs`), which can be `None` (owned), `Memory` (heap-allocated aligned buffer), or `Mmap` (memory-mapped file). This ensures the backing memory outlives borrowed references.

`AlignedMemory` accesses its memory through a raw pointer, as a `Box` moved together with references to its content is undefined behavior for Miri. All loading methods read the data with a single `read_exact` into its final position, in checked mode into memory obtained with `alloc_zeroed`: for alignments up to 16 (on 64 bits) the standard library uses `calloc`, so large allocations are made of pages already zeroed by the operating system. Do not force a larger alignment, or the memory is zeroed explicitly; storing the data at a multiple of 64 makes loading slower in fresh memory and faster in reused memory (up to 9% on Intel, also in unchecked mode).

The loading methods allocate more memory than the data needs (for alignment, and to have zeros after the data), but only the data is passed to the deserialization code (`deser_from_backend` takes a range), or truncated data would be completed with zeros.

The implementations of the traits of `mem_dbg` for `MemCase` are written by hand, with bounds on the deserialization type for all lifetimes (`for<'a>`), as those of `Debug` and of the operators: no safe trait may receive the instance with lifetime `'static`, or a safe implementation could store a reference outliving the backend (`tests/fail/mem_dbg/mem_case_static_mem_size.rs`).

Public items that exist for derived code only are `#[doc(hidden)]` (e.g., `CovariantProof`, `EitherFullOrEpsCopy`, `DeepCopyInSeq`, `FullCopyConsistent`); `Schema` and `SchemaRow` are `#[non_exhaustive]`, so fields can be added. The helper traits (`SerHelper`, `DeserHelper`, `DeserFullHelper`, `DeserEpsHelper`) are deliberately public, as generic code needs them in bounds.

### Derive Macros (`epserde-derive/src`)

`#[derive(Epserde)]` generates `CopyType`, `SerInner`, `Deser`, `DeserFullInner`, `DeserEpsInner`, `TypeHash`, `AlignHash`, and, for zero-copy types, `ZeroCopy` and `PadTo`. Key behavior:
- **Type parameter replacement**: A *replaceable parameter* is a type parameter that occurs in *bare* form (as `T` itself — not inside `PhantomData`, not as a projection like `T::Assoc`) in a field's type. A replaceable parameter of an unmarked field is ε-copy: the derive substitutes it with `DeserType<'a, T>` in the deserialized form. Marking a field with `#[epserde(force_full_copy)]` opts it out (full-copy deserialization, type verbatim); a field with no replaceable parameter and no lifetime parameter is full-copy as well. The type-level `#[epserde(full_copy(T, ...))]` pins listed parameters to full-copy in `DeserType` only (`SerType` still substitutes them): use it when a nested field type holds the parameter full-copy, so the syntactic walk would wrongly ε-substitute it. The naming is intentional: the field marker *forces* a field that could be ε-copy to full-copy, while the type-level form *declares* parameters the local walk cannot see are full-copy. The type-level `#[epserde(phantom(T, ...))]` is the stronger claim: the listed parameters are phantom throughout the type (nested field types hold them only in `PhantomData` slots), so they are excluded from the replaceable-parameter walk entirely — no `SerType`/`DeserType` substitution and no `SerInner`/`DeserFullInner`/`DeserEpsInner` bounds — and can be instantiated with non-serializable types such as `str`. Const parameters are never replaceable (a forwarded const argument is syntactically indistinguishable from a type and must stay verbatim).
- **Lifetime parameters**: a field whose type mentions a lifetime parameter of the type (found by `utils::lifetimes_in`, a scan of the tokens for an apostrophe followed by an identifier: lifetime names cannot be shadowed) is ε-copy unless it is marked `force_full_copy`, and the lifetime parameters occurring in ε-copy fields (`FieldClassification::eps_lifetimes`) are replaced by `'__epserde__desertype` in the deserialization type (`gen_generics_for_deser_type`) and in the bounds transplanted on `DeserType<'a, T>` (`EpsLifetimeSubst`: `T: 'a` becomes a bound with the lifetime of the deserialization type, or the deserialization type would not be well formed), and by the lifetime `'__epserde__deser__eps` of the assertion function in the slot of the `FullCopyConsistent` assertion (`EpsParamSubst`); `SerType` keeps the lifetimes. No reference is detected: `View<'a> { data: &'a [u8] }` supports ε-copy deserialization only because the bound `&'a [u8]: DeserFullInner` of the `DeserFullInner` implementation, which the compiler accepts where the type is defined as it mentions a parameter, never holds; `&'static [u8]` is instead an E0277 at the field. An ε-copy lifetime occurring in a `force_full_copy` field is an error (`FieldClassification::check_lifetimes`, which is why the struct and enum paths return a `syn::Result`), and so is a lifetime parameter on a zero-copy type (`utils::check_zero_copy_lifetimes`, for both derive macros). When the type has no ε-copy type parameter the body of `__check_covariance` is `proof` (`EpserdeParts::has_eps_params`), so the compiler checks the covariance of the deserialization type (`tests/fail/lifetime_invariant.rs`); otherwise it is the transmute preceded by the checks of the ε-copy fields, so the compiler does not check the variance of the replaced lifetimes, and a `PhantomData` field in which a lifetime is not covariant is accepted, as it happens for type parameters. A lifetime occurring in `force_full_copy` fields only is not ε-copy, and the deserialization type keeps it (`FullCopyMarker` in `tests/test_ref_fields.rs`); `full_copy(...)` cannot make full-copy a field mentioning a lifetime parameter. A type with lifetime parameters is never suggested to be zero-copy. In the free constants of the attribute assertions the lifetime parameters are replaced by `'static` (`checked::StaticLifetimes`), as constants do not depend on lifetimes, so a type with lifetime parameters only is checked where it is defined. The walk requiring deep-copy elements in sequences (`collect_seq_forced_deep_params`) does not descend into references, as the replaceable-parameter walk: `&'a [T]` requires `T: ZeroCopy` (`ViewOf` in `tests/test_ref_fields.rs`). `TypeHash` is implemented for `&T` and `&mut T` with `T` sized (they do not overlap with those for `&[T]` and `&str`), so that `PhantomData<&'a ()>` can be a field. Tests: `tests/test_ref_fields.rs`, and the compile-fail tests `view_*`, `ref_*`, `lifetime_*`, `checked_lifetime_field`
- **Kinds of deserialization**: the type-level `#[epserde(deser(full))]`, `deser(eps)`, `deser(full, eps)` (the default) select the deserialization implementations that the derive emits (`EpserdeAttrs::{deser_attr,deser_full,deser_eps}`; `gen_deep_copy_impl` emits `DeserFullInner` if `deser_full`, and `Deser` and `DeserEpsInner` if `deser_eps`). With `deser(full)` the type has no deserialization type, so the assertions of ε-copy deserialization are not emitted (`seq_deep_check`, `full_copy_consistency_check`, and `fixed_point_check`, which is in the body of `_deser_eps_inner`), and the attributes concerning ε-copy only are errors (`force_full_copy`, `full_copy(...)`, `bound(deser = "...")`); the classification of the fields is still computed, as the serialization type depends on it. The attribute is an error on zero-copy types and for `derive(TypeInfo)`, and it does not change the hashes. No reference is detected under `deser(full)`, either: such a type has no deserialization (`tests/fail/deser_full_with_ref.rs`). A type with `deser(full)` in a full-copy field of another type is read in full by both kinds of deserialization of the latter (`Outer` in `tests/test_deser_attr.rs`), whereas a type with `deser(eps)` cannot be the type of a full-copy field, as both deserialization implementations of the containing type require `F: DeserFullInner` for such a field. Repeated kinds and several `deser(...)` attributes accumulate; `phantom(...)` and `bound(ser = "...")` are accepted with `deser(full)`. Tests: `tests/test_deser_attr.rs`, compile-fail tests `deser_*`, `type_info_deser`
- **Could-be-zero-copy assertion**: a constant block in `_ser_inner` reports a type not marked `zero_copy` or `deep_copy` whose fields are all zero-copy. This is the only use of `SerInner::IS_ZERO_COPY`, which is true only for types declared zero-copy, and false by default
- **Generated identifiers**: private names the user never sees start with a double underscore and use double underscores as their only separators; the names in the exported macros (e.g., `check_covariance!`), which users invoke and read, follow the usual conventions (`__epserde__field__x`, `'__epserde__desertype`, `'__epserde__deser__eps`, `__EPSERDE__CHECKED`, `__Epserde__DiscrMirror`, `__Epserde__Tag`, `__EPSERDE__TAGS`), so they cannot clash with user names; as rustc's naming lints reject such names, an identifier located at user code must have the macro's hygiene (`Span::mixed_site()`), or users get `non_snake_case` warnings
- **Method calls in generated code**: methods that traits in the scope of the user could intercept (methods of `Iterator` taking `&mut self`, as a trait method taking the receiver by value has the precedence) must be called with a fully qualified path, or safe code could disable validation (`tests/test_hygiene.rs`)
- Supports structs and enums (unit, named, unnamed variants)

The section "Attributes" of the documentation of the `Epserde` macro is the complete list of the attributes, with links to their descriptions; the sections with the same name of `Serialize` and `Deserialize` list those relevant to each trait. All three must be updated when an attribute is added.

### Standard Type Implementations (`impls/`)

Each file implements serialization for a category: `prim.rs` (primitives, Option), `vec.rs` (Vec with zero/deep-copy specialization), `boxed_slice.rs`, `string.rs`, `array.rs`, `tuple.rs` (up to 12 elements), `wrapper.rs` (`&T`/`&mut T` plus Box/Rc/Arc with erasure), `stdlib.rs` (Range, Bound, ControlFlow, Result, BuildHasherDefault), `slice.rs`, `iter.rs` (SerIter wrapper). References to slices and to strings are serialized as the owning types (`SerType` is `Box<[T::SerType]>` and `Box<str>`); `&[T]` with `T: ZeroCopy` and `&str` implement `Deser` and `DeserEpsInner` (deserialization types `&'a [T]` and `&'a str`, with the code and the alignment of `Vec<T>` and `String`), so they support ε-copy deserialization only: they are the simplest types without `DeserFullInner`, and types containing them inherit the restriction through the bounds (`tests/test_ref_deser.rs`, whose mutation test modifies every byte to every value natively, and under Miri, where that takes hours, the last twelve bytes to four values; compile-fail tests `ref_slice_full`, `ref_outlives_data`). `&T` implements the same two traits (in `wrapper.rs`) under the bound `T: for<'b> ZeroCopy<Type<'b> = &'b T>`, which selects the zero-copy types ε-copy deserialized as references, excluding those deserialized by value (primitive types, whose data might not be aligned, and the zero-sized types of the standard library); it has no `CopyType`, so it cannot be an element of a sequence (compile-fail tests `ref_to_value`, `ref_to_deep_value`, `ref_value_outlives_data`). `&mut T`, `&mut [T]`, and references to deep-copy values and to slices of them can only be serialized.

Implementations differing only in the type are generated by macros: `impl_prim_ser_des_via!` (`bool`, `char`, nonzero integers, through a base type), `impl_unit_ser_des!` (`()`, `PhantomData`, `RangeFull`, `BuildHasherDefault`), `impl_enum!` (`Option`, `Bound`, `ControlFlow`, `Result`), `impl_range!`, `impl_seq!` (`Vec<T>`, `Box<[T]>`), `impl_slice_ref!`, `impl_ser_string!`. In the derive, `gen_deep_copy_impl` (`epserde/helpers.rs`) and `gen_type_info_traits` (`type_info/mod.rs`) are shared by structs and enums.

The speed of this code depends on inlining, and it has been tuned by benchmarking on x86-64; the following choices are deliberate: `_deser_eps_inner` of primitive types forwards to `_deser_full_inner` (reading `backend.data` directly and then calling `skip` takes two to four times the time); validation is `if checked && !valid { return Err }` followed by the unchecked conversion (returning from inside the checked branch is slower); `AlignedCursor::write_bytes` and `write_items` (`impls/iter.rs`) are `#[inline(always)]` (or small writes and `SerIter` are slower); `read_vec` and `eps_values` (`deser/helpers.rs`) are not (forcing inlining more than doubles the time of some nested vectors); `read_vec` writes the elements directly in the spare capacity, with a `match` in place of `?` (with `push` the loop contains a test of the capacity and the code growing the vector, which makes it up to several times slower for small elements; with `?` the elements are copied more times; growing with `try_reserve` and `map_err` in place of `reserve`, or writing the bounds of the loop differently, makes ε-copy deserialization of small elements up to ten times slower on some architectures); `deser_full_vec_zero` is `#[inline(always)]`, allocates the memory directly instead of using `try_reserve_exact`, and reads long vectors in checked mode with the cold function `read_in_chunks`, which fills a separate vector: otherwise, when the vector is an element of another vector or a field of an enum, its three words are written in memory with scalar instructions and immediately read with a vector instruction, and the failed store forwarding makes deserialization of vectors of small vectors up to 20% slower; `pad_align_to` is `#[inline]`, as it is not generic, and in the default release profile it would be a function call for each value; `ser_on_field_write` is `#[inline(always)]` (without the attribute serialization of small values takes up to a third more time); `WriteWithNames::align` and `ReaderWithPos::skip_padding` invoke a function that is not inlined (`write_zeros`, `discard`) only if there is padding (more than 64 bytes of it, for the former); `read_exact` of `SliceWithPos` and `ReaderWithPos` is `#[inline(always)]` (without an attribute on the former, ε-copy deserialization of primitive types takes up to about four times the time in the default release profile; `#[inline]` performs the same), at the price of a slower ε-copy deserialization, with LTO, of structures with several primitive fields (20 to 50% more time with seven fields, as the compiler runs out of registers, but 70% less time in the default release profile); moreover, `ReaderWithPos::read_exact`, `SliceWithPos::skip`, `eps_values`, and `deser_full_vec_zero` do not use `ok_or`, as the error would be built and dropped at each call, and the compiler often does not inline the destructor of `deser::Error`: in `skip` and `eps_values` it made ε-copy deserialization of vectors of small deep-copy values containing zero-copy data up to almost four times slower. Always benchmark both with LTO and with the default release profile, as the results can be opposite.

### PhantomData

`PhantomData<T>` is handled natively by the derive: `T` is substituted inside the phantom slot of the deserialization type, so a parameter that appears both in a `PhantomData` field and elsewhere stays consistent. `PhantomDeserData` of 0.13 was removed in 1.0.0.

## Development Guidelines

This project follows https://github.com/vigna/rust-dev-guidelines. Key conventions:

- Modules use directories with `mod.rs`; plural names for countables (`traits`, `impls`)
- Source file order: declaration → derivable trait impls → macros → inherent impls → crate trait impls → external crate impls → stdlib impls
- Tests return `anyhow::Result<()>` with `?`; avoid `unwrap`/`expect`; actual value first in asserts
- Minimize trait bounds on generics
- Macros reference types with `::` prefix; use `$crate::` in declarative macros

## Features

- `default = ["std", "mmap", "derive"]`; README examples use the safe methods (only `mmap` is unsafe), so keep new README examples checked and keep `unsafe` for the dedicated unchecked example
- `derive`: Procedural macros
- `std`: Standard library support (crate supports `no_std` with `alloc`); also
  enables the `std` features of `anyhow`, `thiserror`, and, if enabled, `mem_dbg`
- `mmap`: Memory-mapped file support (implies `std`)
- `mem_dbg`: `MemDbg`/`MemSize` implementations; it is not a default feature,
  and no other feature enables it (`std` and `mmap` use `mem_dbg?/...`), so
  users do not depend on a 0.x crate unless they ask for it
- `schema`: Schema output for debugging (used only by the examples)
- There is no feature for checked mode (the feature `checked` of 0.13 was
  removed in 1.0.0, and what it enabled is always available), and no trait
  certifying that a type supports it (`Checkable` of 0.13 was removed in
  1.0.0): the safe methods of `Serialize`/`Deserialize` are
  available for all types, as the inner methods are safe functions (see "Mode
  of a backend"). The module `epserde::checked` documents checked mode
  (validation, linear time, memory usage) and the assertions, and contains
  the macros. Zero-copy values are validated in
  checked mode by the zero-copy helpers (`deser_full_zero`,
  `deser_full_vec_zero`, `deser_eps_zero`, `deser_eps_slice_zero`; arrays use
  the first and the third) through the required items
  `ZeroCopy::ANY_BITS`/`ZeroCopy::is_valid_bits` (`is_valid_bits` validates
  zero or more consecutive values in one call, so `bool`/`char`/nonzero use
  branch-free vectorizable folds and arrays/tuples forward to the element
  type; any bit pattern is valid for the primitive numeric types and the
  zero-sized types; the other definitions are those of `bool`, `char`, nonzero
  integers, arrays,
  tuples, and of the derive for zero-copy structs, field by field at
  `offset_of!`, and zero-copy enums, via a local field-less mirror of the tag
  with the same repr and discriminants, discriminants mentioning `Self` evaluated in a local trait implementation, and
  the `repr(C)` layout of each variant's fields after the union-aligned tag).
  `SerInner` has four required constants on which the assertions are based,
  none of which affects safety (hand-written implementations define them with
  `chain_constants!`, invoked inside `impl SerInner`; the derive emits there
  the hidden `epserde::__chain_constants!([F, ...] { no padding in the layout
  } { instance asserts })` (`gen_assertion_constants` in
  `epserde-derive/src/epserde/checked.rs`), which `chain_constants!` also
  expands to, so the chaining of all four constants is defined in one place).
  `NO_PADDING: bool`
  (false if a zero-copy type involved has padding, so that serialization copies
  its values), `NO_BIT_SCAN: bool` (false if a vector, boxed slice, or slice has
  a zero-copy element type with
  `ANY_BITS == false`; single values are fine, as they are validated in time
  bounded by their size) and `NO_UTF8_SCAN: bool` (false on strings) are plain
  conjunctions of the fields' constants, so they can be chained directly. The
  constants of sequences depend on the copy type of the elements, so they are
  in the helper trait `SerHelper<C>`, too (macro `helper_constants!` forwards
  those of `SerInner` to it): the `Zero` implementations for slices and
  `SerIter` use `ZeroCopy::NO_PADDING_BYTES` and `ZeroCopy::ANY_BITS` of the element
  type (`zero_seq_constants!`), the `Deep` ones chain the constants of the
  element type, and arrays follow the rule of single values (`N == 0 ||` the
  constant of the element type). `SerHelper` is implemented for `[T]`, `[T;
  N]`, and `SerIter` only: `Vec<T>`, `Box<[T]>`, `&[T]`, and `&mut [T]`
  implement `SerInner` under the bound `[T]: SerHelper<<T as CopyType>::Copy>`
  and delegate to the slice, so generic code serializing sequences of `T`
  needs that bound only (`test_seqs_from_slice_bound` in
  `tests/test_generics.rs`). The
  attributes `#[epserde(no_padding)]`,
  `#[epserde(no_bit_scan)]`, and `#[epserde(no_utf8_scan)]`
  (`gen_attribute_assertions`) emit, for each
  field type not mentioning type/const parameters, a free constant (or, if the
  field type mentions `Self` in a type without parameters, a statement in the
  implementation of a local trait, evaluated by a free constant) spanned at the
  field type evaluating `<F as SerInner>::ASSERTIONS` (all
  three, so a concrete
  instantiation of a generic type violating its attributes is an error at the
  field, under `cargo check`), plus an assertion of `<F as SerInner>::NO_PADDING` or
  `<F as SerInner>::NO_..._SCAN`. For a zero-copy type
  without type/const parameters, `no_padding` also emits a free constant with
  the type's own layout check (with `Self` replaced by
  the type name). On zero-copy types `no_bit_scan` asserts the fields'
  `ANY_BITS` (so sequences of the type are not scanned); it is rejected on
  zero-copy enums, and `no_utf8_scan` is rejected on zero-copy types.
  `assert_no_padding!`/`assert_no_bit_scan!`/`assert_no_utf8_scan!` assert the
  constants of given types, and
  evaluate the types' `ASSERTIONS` (checking the
  instantiation), mirroring the attributes. `chain_constants!(T, ...)`
  defines the four
  constants by chaining those of the given types (optional trailing
  `; no_padding = e, no_bit_scan = e, no_utf8_scan = e`, in any order, are ANDed
  in, for zero-copy types with padding and for code validating in linear time
  itself; the chaining functions are hidden, so the macro is the
  only documented way). The fourth constant, `ASSERTIONS: ()`,
  is evaluated by every safe method (serialization and deserialization;
  `SerInner` is a supertrait of `Serialize`):
  std generic impls and derived impls chain it through
  `checked::__chain_assertions::<F>()` (rustc evaluates eagerly, even in `cargo
  check`, any constant of a concrete type named in a compiled body, and the
  generic const fn defers the evaluation), and for derived types with type/const
  parameters it also asserts the attributes on the instantiation
  (`assert!(Self::NO_PADDING)`, `assert!(Self::NO_BIT_SCAN)`, ...), so
  instantiations violating an attribute fail at `cargo build`, also when
  nested. Non-generic types skip these asserts, as the definition-time free
  constants already cover all their fields (and would duplicate errors). The
  attribute `#[epserde(checkable)]` of 0.13 is an error of the attribute
  parser, for both derive macros (`tests/fail/checked_checkable.rs`). The
  canonical user-facing description of the attributes is the "Assertions"
  section of the `checked` module docs; README, derive docs, and CHANGELOG
  summarize and link to it. No zero-copy type is uninhabited (an enum without
  variants cannot be `repr(C)`, E0084), which is why validation skips
  zero-sized values.

Every feature must compile in isolation with `--no-default-features`.

Without `std`, the crate must compile also on targets without atomic pointers, so everything concerning `Arc` is conditional on `target_has_atomic = "ptr"`; CI builds it for `thumbv6m-none-eabi` (locally, use `RUSTFLAGS=""`, as `target-cpu=native` does not apply to other targets).

## Key Invariants

- Zero-copy types must be `#[repr(C)]` and contain no references
- Type hashes include alignment/padding info — mismatches cause deserialization errors
- Serialization never reads padding bytes, as they are uninitialized, and creating a `&[u8]` containing them is already undefined behavior: zero-copy values are written with `WriteWithNames::write_values`, which writes directly their memory representation if `ZeroCopy::NO_PADDING_BYTES` is true, and otherwise copies them to a buffer of about 128 KiB as `MaybeUninit<u8>` and replaces padding with zeros (`write_clearing_padding` in `ser/helpers.rs`, which copies a single value of at most 1 KiB to a buffer on the stack, and invokes `write_many_clearing_padding`, to which the following description applies, in the other cases; `clear_padding_bytes` is implemented by the derive in `epserde-derive/src/epserde/padding.rs`). `ZeroCopy::NO_PADDING_BYTES` concerns the bytes of a zero-copy type, `SerInner::NO_PADDING` is recursive through deep-copy types; they must coincide on zero-copy types, which `WriteWithNames::write_values` asserts in a constant block (`ser::helpers::check_no_padding`, tested by a pair of doctests of `checked::CompileChecks`). Padding is cleared using masks of bytes (`PaddingMasks`), one for each *padding kind* (hidden items `ZeroCopy::__PADDING_KINDS`, `__padding_kind`, and `__clear_padding_of_kind`, which clears the padding of a kind without a value; kinds are unknown, i.e., 0, for arrays of enums, enums containing enums, and hand-written types, and then `clear_padding_bytes` is called on each value): structures have one kind, whose mask is repeated to about 4 KiB and applied by a single loop; enums have a kind for each variant, whose masks are applied value by value in steps of 16 bytes, or, for values smaller than 12 bytes, copied to a block of 1 KiB applied by a single loop. Pieces are 128 KiB blocks of the output, aligned to their size, as files in the page cache are written faster (smaller blocks are slower on files, larger ones in memory); if the buffer cannot be allocated, the block size is halved, down to the buffer on the stack (`tests/test_padding_alloc.rs`); masks, which are at most a few KiB, are assumed to fit. The speed of this code is fragile: the loops must read the source unconditionally (or they are not vectorized on aarch64) and must be in functions marked `inline(never)` (or some sizes, such as enums of 40 bytes, are eight times slower). Finding the kinds that occur while copying, instead of computing all masks in advance, was slower. Any change must be benchmarked on x86-64 (native and generic) and aarch64, with structures and enums of several sizes (4 to 1000 bytes), random and regular variants, and some variants missing; report times relative to those of types without padding. `tests/test_padding.rs` serializes values whose padding is 0xFF
- A *replaceable parameter* is a type parameter occurring in bare form (as `T` itself, not inside `PhantomData` and not as a projection like `T::Assoc`) in a field's type. Every replaceable parameter of an unmarked field is ε-copy; the derive substitutes it with `<T as Deser>::Type<'_>` in the deserialization type. An unmarked field whose type mentions a lifetime parameter is ε-copy, too, and the derive substitutes the lifetime with that of the deserialization type. Marking a field with `#[epserde(force_full_copy)]` pins it to full-copy deserialization, keeps its type verbatim in the deserialization type, and excludes its replaceable parameters from the ε-copy set. Fields with no replaceable parameter and no lifetime parameter default to full-copy as well, since they have nothing to substitute. The type-level `#[epserde(full_copy(T, ...))]` instead removes listed parameters from the *deserialization* substitution set only (`SerType` keeps substituting them, since σ-normalization is orthogonal to the ε/full witness): a field whose only replaceable parameters are forced, and whose type mentions no lifetime parameter, is then full-copy deserialized. It is the declarative alternative to the fixed-point bound `T: for<'a> Deser<Type<'a> = T>` (the hint of `EitherFullOrEpsCopy`) for resolving an ε-copy/full-copy mismatch, and is rejected on zero-copy types, const parameters, and unknown idents. Pinning is sound only when the field type actually holds the parameter full-copy (so its own `DeserType` keeps it verbatim); when a pinned parameter shares a field with an ε-copy parameter *and* the field type deserializes the pinned one ε-copy (e.g. `ControlFlow<F, E>`), the derive emits a `FullCopyConsistent` assertion that surfaces an actionable diagnostic instead of a raw slot mismatch. Because the broken case is syntactically indistinguishable from the legitimate one (`Inner<F>` holding `F` in a `force_full_copy` slot alongside an ε-copy `G` in the same field), the check is type-level: it stays silent when the field's real `DeserType` matches the emitted slot. The type-level `#[epserde(phantom(T, ...))]` makes the stronger claim that the listed parameters are phantom throughout the type: they are removed from the replaceable-parameter walk altogether, so *both* substitution sets leave them verbatim and no `SerInner`/`DeserFullInner`/`DeserEpsInner` bounds are emitted for them, allowing instantiation with non-serializable types (e.g., `str`). It shares the `full_copy` rejections and is additionally mutually exclusive with `full_copy` on the same parameter. When transplanting a parameter's bounds onto its substituted forms, relaxed bounds (`?Sized`) are filtered out, as Rust permits them only on the item's own type parameters.

## Planned

Work that the design of 1.0.0 left for later:

- A length hint for checked full-copy deserialization from a reader. Without
  it a vector preallocates 64 KiB and grows as its elements are read (see
  "Build & Test Commands"), which is why `deserialize_full` of a large vector
  of zero-copy values takes several times the time of
  `deserialize_full_unchecked`; the hidden `ReadWithPos::__remaining_hint`
  stays as it is until then.
- Making sux-rs and webgraph-rs compile against 1.0.0 (sux-rs names
  `DeserInner` in `bound(deser = "...")` attributes and uses the methods
  ending with `_checked`; webgraph-rs names `DeserInner` in bounds).
