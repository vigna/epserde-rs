# Change Log

## [1.0.0]

### Migrating from 0.13

The serialized data and the type hashes are unchanged: 1.0.0 deserializes
what 0.13 serialized, with the exception of types containing
`PhantomDeserData`.

Changes concerning all code:

| In 0.13 | In 1.0.0 |
|---|---|
| The safe methods end with `_checked` and require `Self: Checkable` | The safe methods have no suffix and no such bound; the names ending with `_checked` do not exist |
| The names without suffix are unsafe, unchecked, and deprecated | They are the safe methods: code invoking them deserializes in checked mode |
| Serialization has checked and unchecked methods | It has the three safe methods `serialize`, `serialize_with_schema`, and `store` only |
| The feature `checked` (default) enables the safe methods | No feature is involved: remove `checked` from the features you enable |
| `unsafe impl Checkable`, `#[epserde(checkable)]`, `assert_checkable!`, bounds `T: Checkable` | They do not exist: remove them |
| `use epserde::prelude::*` brings the methods into scope | The same: the prelude exports the new traits |
| `use epserde::prelude::*` brings `Zero` and `Deep` into scope | `use epserde::traits::{Deep, Zero}` |
| `ser::Error::FileOpenError(err)`, `deser::Error::FileOpenError(err)` | `FileOpenError { path, source }`, where `source` is the former `err` |
| `use epserde::deser::Deserialize` brings the methods into scope | The methods are in `DeserializeFull` and `DeserializeEps`; code with a bound `T: Deserialize` invokes them on `T` without imports |
| `<T as DeserInner>::DeserType<'a>`, bounds `T: DeserInner<DeserType<'a> = ...>` | `<T as Deser>::Type<'a>`, bounds `T: Deser<Type<'a> = ...>`, with the addition of `T: DeserFullInner` or `T: DeserEpsInner` if the code deserializes `T`, too, as `Deser` provides the type only; the alias `DeserType<'a, T>` is unchanged |
| `<T as DeserInner>::eps_align_of()` | The constant `<T as DeserEpsInner>::EPS_ALIGN_OF` |
| `read_mem(reader, size)`, `read_mmap(reader, size, flags)` | `read_mem(&mut reader, size)`, `read_mmap(&mut reader, size, flags)`; the same for the unchecked versions |
| `PhantomDeserData<T>` | `PhantomData<T>`; the type hash changes |
| `deser::read::ReadNoStd`, `traits::copy_type::ZeroCopy`, ... | `deser::ReadNoStd`, `traits::ZeroCopy`, ...: the items of `ser`, `deser`, and `traits` have the short path only |
| `Flags` exists without the feature `mmap` | It requires the feature `mmap`, as the methods using it |
| A useless `#[epserde(force_full_copy)]` causes a warning; `#[epserde(bound(...))]` on a zero-copy type is accepted | They are errors: remove the former, and write the bounds of the latter in the declaration of the type |
| `serialize_with_schema`, `Schema`, `SchemaRow`, and `SchemaWriter` are always available | Enable the feature `schema` |
| The feature `std` enables `mem_dbg` | Enable `mem_dbg` if you use `MemDbg` or `MemSize` on the structures of ε-serde |
| `serialize`, `serialize_with_schema`, `store`, `deserialize_full`, and `deserialize_eps` return `ser::Result` or `deser::Result` | They return `anyhow::Result`, as the loading methods: to match on the error, use `error.downcast_ref::<deser::Error>()` (or `ser::Error`) |

Changes concerning hand-written implementations of the traits:

| In 0.13 | In 1.0.0 |
|---|---|
| `checkable_constants!` inside `unsafe impl Checkable` | `chain_constants!`, with the same syntax, inside `impl SerInner` |
| `unsafe fn _ser_inner`, `_deser_full_inner`, `_deser_eps_inner`; `unsafe` blocks to invoke them and the helpers | Safe functions; `_deser_full_inner` has the parameter `B: ReadWithPos`, the type of the backend, and `_deser_eps_inner` the parameter `const CHECKED: bool` |
| `unsafe impl CopyType`, with the optional items `ANY_BITS`, `is_valid_bits`, `NO_PADDING`, `clear_padding` | `impl CopyType`; zero-copy types also `unsafe impl ZeroCopy`, with the required items `ANY_BITS`, `is_valid_bits`, `NO_PADDING_BYTES`, `clear_padding_bytes` |
| `<T as PadTo>::pad_to()` | The constant `<T as PadTo>::PAD_TO` |
| A bound `T: DeserInner` used to invoke `_deser_full_inner` or `_deser_eps_inner` | `T: DeserFullInner` or `T: DeserEpsInner` |
| One hand-written `impl DeserInner` with both methods | Up to three implementations (`Deser`, `DeserFullInner`, `DeserEpsInner`); `EPS_ALIGN_OF` is required |
| A method that panics or returns `FullCopyUnsupported` | The trait is not implemented |
| `SliceWithPos::new` and `ReaderWithPos::new` create a backend in unchecked mode, `new_checked` in checked mode | `new` creates a backend in checked mode, the unsafe `new_unchecked` in unchecked mode |
| `ReadWithPos` can be implemented, and has the run-time method `is_checked` | It is sealed; the mode is the associated constant `CHECKED`, written `B::CHECKED` in `_deser_full_inner` |
| `"Name".hash(hasher)`, `size.hash(hasher)` in hand-written `TypeHash` and `AlignHash` | `hash_str(hasher, "Name")`, `hash_usize(hasher, size)` (of `traits`): the bytes are the same, and they do not depend on the version of the compiler |
| `value.type_hash_val(&mut hasher)`, `value.align_hash_val(&mut hasher, &mut offset_of)` | `T::type_hash(&mut hasher)`, `T::align_hash(&mut hasher, &mut offset_of)`, where `T` is the type of `value` |
| `WriteWithNames::write_bytes` | `WriteWithNames::write_values`, which receives the values in place of their bytes |
| `ser::ser_zero`, `deser::deser_eps_zero`, ... | `ser::helpers::ser_zero`, `deser::helpers::deser_eps_zero`, ... |

The methods are renamed as follows:

| 0.13 | 1.0.0 |
|---|---|
| `serialize_checked`, `serialize_with_schema_checked`, `store_checked` | `serialize`, `serialize_with_schema`, `store` |
| `serialize_unchecked`, `serialize_with_schema_unchecked`, `store_unchecked` | `serialize`, `serialize_with_schema`, `store` (remove the `unsafe` block) |
| `deserialize_full_checked`, `load_full_checked` | `deserialize_full`, `load_full` |
| `deserialize_eps_checked`, `read_mem_checked`, `load_mem_checked`, `read_mmap_checked`, `load_mmap_checked` | `deserialize_eps`, `read_mem`, `load_mem`, `read_mmap`, `load_mmap` |
| `mmap_checked` | `mmap` (unsafe: the file must not be modified while it is mapped) |
| the eight deserialization methods ending with `_unchecked` | the same names |

The names ending with `_checked` do not exist. For such a name the compiler
suggests the method with the most similar name, which is the unsafe one
(e.g., `deserialize_eps_unchecked` for `deserialize_eps_checked`): remove
the suffix instead.

In 0.13 the names without suffix were deprecated aliases of the unsafe
unchecked methods. Code invoking them compiles, with a warning for the
unnecessary `unsafe` block, but it deserializes in checked mode, which takes
linear time on strings and on sequences of zero-copy values whose type has
invalid bit patterns (e.g., `Vec<bool>`). If the data comes from a correct
serialization, the methods ending with `_unchecked` avoid that cost.

### New

- `DeserializeFull::read_full(&mut reader, size)` deserializes as
  `deserialize_full`, but it knows the size of the serialized data, so it can
  allocate large vectors of zero-copy values at once, which makes it up to
  twice as fast on them. The size is used only to allocate memory: a wrong
  one does not change the result.

- References to slices of zero-copy values and to strings support ε-copy
  deserialization: `<&[T]>::deserialize_eps` and `<&str>::deserialize_eps`
  return a reference to the serialized data, and so do the types containing
  them (e.g., `Vec<&str>`, or a derived `Data<&[u64]>`). As a reference cannot
  own the data, these types do not support full-copy deserialization. The
  serialized data is that of `Vec<T>` and `String`, as in 0.13.

- References `&T` to zero-copy values support ε-copy deserialization, too,
  provided that the deserialization type of `T` is `&T`: this happens for
  zero-copy structures and enums, tuples, and arrays of zero-copy values, but
  not for primitive types, nonzero integers, and the zero-sized types of the
  standard library, which are ε-copy deserialized by value. The serialized data
  is that of `T`, as in 0.13.

- The derive macros support lifetime parameters. A field whose type mentions
  a lifetime parameter is ε-copy, and the deserialization type replaces the
  lifetime with its own: for example, the deserialization type of `struct
  View<'a> { data: &'a [u8], name: &'a str }` is `View<'b>`, and its
  references point to the serialized data. The fields can be references to
  slices of zero-copy values, references to strings, references to zero-copy
  values, and types deriving `Epserde` with lifetime parameters. A type
  containing a reference supports ε-copy deserialization only. The lifetime of a
  reference must be a parameter of the type, a replaced lifetime parameter
  cannot occur in a field marked `#[epserde(force_full_copy)]`, and zero-copy
  types cannot have lifetime parameters. A type parameter inside a reference is
  full-copy: if it occurs also in an ε-copy field, outside of references, an
  error suggests to list it in `#[epserde(full_copy(...))]`.

- `TypeHash` is implemented for `&T` and `&mut T`, so that `PhantomData<&'a
  T>` can be used as a marker for a lifetime parameter.

- The type-level attribute `#[epserde(deser(...))]` selects the kinds of
  deserialization that the derive macro implements. With `deser(full)` the
  type supports full-copy deserialization only: it has no deserialization
  type, so the rules of ε-copy deserialization do not apply to it (e.g., a
  field of type `Vec<A>` can have a zero-copy parameter `A`). With
  `deser(eps)` the type supports ε-copy deserialization only. Without the
  attribute the macro implements both kinds, as `deser(full, eps)` does.

- The derive macros support types with a where clause, and the macro `Epserde`
  supports bounds mentioning other type parameters (e.g., `T: AsRef<U>`) and
  bounds with their own lifetimes (e.g., `F: for<'a> PartialEq<&'a str>`).

### Changed

- `Serialize::store` returns the number of bytes written, as `serialize`.

- The messages of the errors and of the compile-time diagnostics follow the
  style of those of the compiler: they start with a lowercase letter, have no
  final period, and code is between backticks.

- The variants `FileOpenError` of `ser::Error` and `deser::Error` contain the
  path of the file, which is part of their message.

- `ser::write_header`, `deser::check_header`, and `pad_align_to` are not part
  of the public API.

- The prelude does not export `Zero` and `Deep`, whose names would be
  ambiguous with those of other glob imports (e.g., the trait `Zero` of
  num-traits): hand-written implementations of `CopyType` import them from
  `traits`.

- Serializing a `SerIter` a second time returns the new error
  `ser::Error::IteratorConsumed`, in place of serializing an empty sequence,
  as the first serialization consumed the iterator.

- The type and alignment hashes pass bytes to the hasher only through
  `Hasher::write`, using the new functions `hash_str` and `hash_usize` of
  `traits`, so they do not depend on the bytes that the implementations of
  `Hash` of the standard library pass to a hasher, or on the output of
  `stringify!`, both of which might change with the version of the compiler.
  The hashes are unchanged. Hand-written implementations of `TypeHash` and
  `AlignHash` should use the new functions in place of `Hash::hash`.

- The safe methods have no suffix, and serialization has safe methods only:
  the table of the names is in the section above.

- All methods of `Serialize`, `DeserializeFull`, and `DeserializeEps` return
  an `anyhow::Result`, as the loading methods did: the error contains a stack
  trace if backtraces are enabled (e.g., with `RUST_BACKTRACE=1`). The errors
  of type `ser::Error` and `deser::Error` can be recovered with
  `downcast_ref`. The methods of the inner traits return `ser::Result` and
  `deser::Result`, as before.

- `SerInner::IS_ZERO_COPY` is true only for zero-copy types, it is false by
  default, and it is used only to report types that could be declared as
  zero-copy: hand-written implementations for deep-copy types need not define
  it. The function `check_zero_copy` of `ser::helpers`, which checked the
  constant at run time, and the constant `CopySelector::IS_ZERO_COPY` do not
  exist: whether a type is zero-copy is checked by the compiler, as `ZeroCopy`
  must be implemented.

- `ReadWithPos::align` is replaced by `skip_padding`, which does not test the
  address of the data. The address of ε-copy deserialized data must be a
  multiple of the alignment of its type, and not of `PadTo::PAD_TO`: on 32-bit
  x86, where the two values are different for `u64`, some addresses that yielded
  `AlignmentError` are accepted. The value of `EPS_ALIGN_OF` is always
  sufficient, as before.

- `PadTo::PAD_TO` must be a power of two: the value zero, which meant that no
  alignment is necessary, is replaced by one, which has the same effect, and
  `pad_align_to` panics if its second argument is zero. The constant is one for
  `()`, `PhantomData`, `RangeFull`, and `BuildHasherDefault`. The serialized
  data and the hashes are the same.

- The methods `TypeHash::type_hash_val`, `AlignHash::align_hash_val`, and
  `WriteWithNames::write_bytes` do not exist: the first two invoked the
  associated function of the type of a value, and the last one was used by
  `write_values` only.

- Each item has a single path, besides those in the prelude. The modules
  `ser::write`, `ser::write_with_names`, `deser::mem_case`, `deser::read`,
  `deser::reader_with_pos`, `deser::slice_with_pos`, `traits::copy_type`, and
  `traits::type_info` are private, and their items are in `ser`, `deser`, and
  `traits`. The functions for hand-written implementations are in
  `ser::helpers` and `deser::helpers` only.

- `Flags` requires the feature `mmap`, so `bitflags` is an optional
  dependency.

- Attributes of the derive macro that have no purpose are errors:
  `#[epserde(force_full_copy)]` on a field that is full-copy also without it
  (in 0.13, a warning was printed at each build), and
  `#[epserde(bound(...))]` on a zero-copy type, which performs no
  substitution.

- The methods loading data into memory (`read_mem`, `load_mem`, `read_mmap`,
  `load_mmap`, and their unchecked versions) allocate exactly the memory that
  the data needs. In 0.13 the data could be followed by a few zeros, which were
  not part of any deserialized value, but unsafe code reading beyond the end of
  a value might have relied on them.

- The methods `read_mem` and `read_mmap`, and their unchecked versions, receive
  a mutable reference to the reader, as `deserialize_full` does, so the reader
  can be used again after the call, also without the standard library.

- The fields `self_type_name` and `self_ser_type_name` of the variants
  `TypeHashMismatch` and `AlignHashMismatch` of `deser::Error` have type
  `&'static str` in place of `String`.

- `BuildHasherDefault` does not implement `PadTo`, which concerns zero-copy
  types only.

- `serialize_with_schema`, `Schema`, `SchemaRow`, and `SchemaWriter` require the
  feature `schema`, which is not enabled by default. The examples print the
  schema, so they require it, too.

- The feature `mem_dbg` is not enabled by default: the features `std` and
  `mem_dbg` are independent, so `mem_dbg` is a dependency only if you enable
  its feature, which is available also without the standard library. The
  names `epserde-derive` and `mmap-rs` are not features: use `derive` and
  `mmap`.

- The feature `checked` does not exist: the module `checked`, the safe
  methods, and the attributes and macros asserting properties of types are
  always available. Remove `checked` from the features you enable.

- The trait `Checkable` does not exist: the safe methods are available for
  all types. Remove the bounds `T: Checkable`, the attribute
  `#[epserde(checkable)]` (the derive macros report it as an error), and the
  invocations of `assert_checkable!`.

- Full-copy and ε-copy deserialization have separate traits, so a type can
  support just one of them. `DeserInner` is replaced by `DeserFullInner`
  (`_deser_full_inner`) and `DeserEpsInner` (`_deser_eps_inner` and
  `EPS_ALIGN_OF`), and the methods of `Deserialize` belong to `DeserializeFull`
  (`deserialize_full_*`, `load_full_*`) and `DeserializeEps` (all the others);
  `Deserialize` is implemented by the types implementing both, and has no
  methods. All three traits are in the prelude: code importing `Deserialize`
  by path to call its methods must import the trait defining them. Standard
  types and derived types implement each trait when their type arguments and
  fields do. A hand-written type supporting ε-copy deserialization only
  implements `Deser` and `DeserEpsInner`; one supporting full-copy
  deserialization only implements `DeserFullInner`.

- The deserialization type is in its own trait, `Deser`, a supertrait of
  `DeserEpsInner`, with name `Type`: write `<T as Deser>::Type<'a>` in place of
  `<T as DeserInner>::DeserType<'a>`, and `Deser<Type<'a> = ...>` in place of
  `DeserInner<DeserType<'a> = ...>` (the alias `DeserType<'a, T>` works as
  before). Hand-written implementations move the type and the covariance check
  (`check_covariance!` or `unsafe_assume_covariance!`) to an implementation of
  `Deser`. `MemCase<S>` requires `S: Deser`.

- A derived deep-copy type supports each kind of deserialization that its
  fields support: the implementation of `DeserFullInner` requires that the
  type of every field implements `DeserFullInner`, and the implementation of
  `DeserEpsInner` that every ε-copy parameter implements `DeserEpsInner` and
  the type of every full-copy field implements `DeserFullInner`. Thus, if
  `S` supports ε-copy deserialization only, so does a derived `Pair<S>`. The
  bounds of `#[epserde(bound(deser = "..."))]` apply to the implementations of
  `Deser` and `DeserEpsInner`. A parameter listed in
  `#[epserde(full_copy(...))]` needs to support full-copy deserialization
  only.

- `ZeroCopy` is an unsafe trait that must be implemented: it has no blanket
  implementation, and `CopyType` is a safe trait containing the associated
  type `Copy` only. The items specifying the valid bit patterns and the
  padding of a zero-copy type are required items of `ZeroCopy`: `ANY_BITS`,
  `is_valid_bits`, `NO_PADDING_BYTES` (it was `CopyType::NO_PADDING`), and
  `clear_padding_bytes` (it was `CopyType::clear_padding`). The derive macro
  implements `ZeroCopy` for the types marked with `#[epserde(zero_copy)]`. In
  hand-written implementations, remove `unsafe` from the implementations of
  `CopyType`, and for zero-copy types add an `unsafe impl ZeroCopy` defining
  the four items. The constants `ZeroCopy::NO_PADDING_BYTES` and
  `SerInner::NO_PADDING` of a zero-copy type must be equal, which is checked
  at compile time where its values are serialized.

- The inner methods are safe functions: `SerInner::_ser_inner`,
  `DeserFullInner::_deser_full_inner`, `DeserEpsInner::_deser_eps_inner`, the
  methods of the helper traits, `WriteWithNames::write`, and the helpers
  `ser_zero`, `ser_slice_zero`, `ser_slice_deep`, `deser_full_zero`,
  `deser_full_vec_zero`, `deser_full_vec_deep`, `deser_eps_zero`,
  `deser_eps_slice_zero`, and `deser_eps_vec_deep`. `_deser_eps_inner` has a
  new const parameter for the mode of its backend:
  `fn _deser_eps_inner<'a, const CHECKED: bool>(backend: &mut SliceWithPos<'a,
  CHECKED>)`, and so do the helpers for ε-copy deserialization. In hand-written
  implementations, remove `unsafe` from the methods and from the blocks around
  their invocations, and add the parameter. The unchecked deserialization
  methods and the constructors of unchecked backends are the only way to
  deserialize without validation, and the documentation of `Deserialize` states
  what who invokes them promises.

- The mode of a deserialization backend is part of its type: `SliceWithPos`
  and `ReaderWithPos` have a new parameter `const CHECKED: bool`, whose default
  is `true`. `SliceWithPos::new` and `ReaderWithPos::new` create a backend in
  checked mode (in 0.13, in unchecked mode), the unsafe `new_unchecked` creates
  a backend in unchecked mode, and `new_checked` does not exist. `ReadWithPos`
  has an associated constant `CHECKED`, which replaces `is_checked`, and the new
  methods `slice_in_mode` and `reader_in_mode`, which return a backend in the
  mode of their receiver, for code creating a backend while deserializing.
  `ReadWithPos` is sealed: `SliceWithPos` and `ReaderWithPos` are the only
  backends. The type of the backend is a named parameter of `_deser_full_inner`
  (`fn _deser_full_inner<B: ReadWithPos>(backend: &mut B)`), so that its code
  can write `B::CHECKED`, and of the helpers `deser_full_zero`,
  `deser_full_vec_zero`, and `deser_full_vec_deep`: if you specify their type
  arguments, add `_` (e.g., `deser_full_zero::<T, _>`).

- The constants `NO_PADDING`, `NO_BIT_SCAN`, `NO_UTF8_SCAN`, and `ASSERTIONS`,
  on which the attributes and the macros asserting properties of types are
  based, are required constants of `SerInner` (they were in `Checkable`), and
  of the helper trait `SerHelper`. A hand-written implementation of `SerInner`
  defines them with the macro `chain_constants!`, which replaces
  `checkable_constants!` and has the same syntax: move the invocation from the
  implementation of `Checkable` to that of `SerInner`.

- All methods of `Serialize` are provided, and its only implementation is the
  blanket one: the required method `ser_on_field_write` does not exist. The
  methods evaluate the assertions made by the attributes of the types involved
  (in 0.13, the checked methods only), so serializing an instantiation of a
  generic type that violates an attribute is a compile-time error. `SerInner`
  is a supertrait of `Serialize`.

- Alignments are associated constants: `DeserEpsInner::EPS_ALIGN_OF` replaces
  `DeserInner::eps_align_of()`, and `PadTo::PAD_TO` replaces `PadTo::pad_to()`.
  `EPS_ALIGN_OF` is required: the default value, which might be insufficient,
  does not exist. The methods loading data into memory check when the program
  is built that the constant is a power of two.

- ε-copy deserialization tests only the addresses of the data it references:
  full-copy fields (fields whose type has no replaceable parameter, or marked
  with `#[epserde(force_full_copy)]`) are copied from any address, and
  `EPS_ALIGN_OF` of a derived deep-copy type is the maximum over its ε-copy
  fields. For example, the alignment of `struct S { v: Vec<u64> }` was 8 and
  is 1. Every address accepted by 0.13 is accepted by 1.0.0.

- The helper trait `DeserHelper` is split into `DeserHelper` (the
  deserialization type), `DeserFullHelper`, and `DeserEpsHelper`; its
  associated type `FullType` does not exist.

- `SerHelper` is no longer implemented for `Vec<T>` and `Box<[T]>`, whose
  implementations of `SerInner` are bounded by
  `[T]: SerHelper<<T as CopyType>::Copy>`, as those of `&[T]` and `&mut [T]`:
  generic code serializing sequences of `T` needs that bound only.

- `ser::helpers::ser_zero_unchecked` does not exist: use
  `WriteWithNames::write_values` on a slice of one element.

- The enum `MemBackend` is private, and the type alias `MemoryAlignment` does
  not exist: they were not mentioned by any public method, and the variants of
  the former depended on the enabled features and on types of other crates.

- `Schema` and `SchemaRow` are `#[non_exhaustive]`: their fields can be read,
  but instances cannot be created outside the crate, except for the default
  instance of `Schema`.

- The items of `deser` used by derived code only (`CovariantProof`,
  `EitherFullOrEpsCopy`, `DeepCopyInSeq`, `FullCopyConsistent`, and
  `__check_type_covariance`) are hidden from the documentation, and they are
  not part of the stable API. Hand-written implementations use
  `check_covariance!` and `unsafe_assume_covariance!`.

- `PhantomDeserData`, deprecated since 0.13.0, does not exist: use
  `PhantomData`. The type hash of a type changes with the replacement, so data
  serialized with `PhantomDeserData` must be serialized again.

- `deser::Error::FullCopyUnsupported` does not exist: a type that does not
  support full-copy deserialization does not implement `DeserFullInner`, and
  calling a full-copy method on it is a compile-time error.

- `Owned<T>` implements `Deser` only: it was never possible to serialize
  or deserialize it (the methods panicked), and now it is a compile-time error.

### Improved

- Deserialization of vectors of deep-copy values is faster: ε-copy
  deserialization is up to several times as fast, in particular if the values
  are small or contain zero-copy data (e.g., vectors of vectors of integers),
  and full-copy deserialization is moderately faster.

- Serialization of small zero-copy values, and in particular of those with
  padding, is up to twice as fast.

- `read_mem` and `load_mem` read all data with a single operation, as their
  unchecked versions, and request zeroed memory to the allocator, which makes
  loading large files faster. The memory is allocated with the alignment
  `EPS_ALIGN_OF`, whereas previously it was always aligned to at least 64 bytes.

- The crate does not depend on `aliasable` any longer.

- If the bound `DeepCopy` on a type parameter is missing, the compiler reports
  just one error for each field requiring it. Previously, many other errors
  followed, and one of them suggested a bound on a hidden trait.

### Fixed

- ε-copy deserialization of zero-copy data tests the alignment of the address
  before creating a reference to the data. With a hand-written zero-copy type
  whose `PadTo::PAD_TO` is smaller than its alignment, at a misaligned address
  a reference to bytes that had not been validated existed for a moment before
  `AlignmentError` was returned.

- The implementation of `Deser` generated by the derive macro checks that
  the types of the fields of the deserialization type are the expected ones. If
  a full-copy field contained an associated type of an ε-copy type parameter,
  its type in the deserialization type could be different and not covariant, and
  safe code could use a `MemCase` to access memory that had been freed.

- `MemCase<S>` implements the traits of `mem_dbg` only if the deserialization
  type of `S` implements them for all lifetimes. Previously, an implementation
  for the lifetime `'static` was sufficient, and it could store references to
  the data outliving the `MemCase`.

- A type containing a type marked with `#[epserde(deep_copy)]` whose fields are
  all zero-copy is no longer reported as a type that could be zero-copy.

- The derive macro generates correct code for types with a field mentioning both
  a type parameter listed in `#[epserde(full_copy(...))]` and an associated type
  of another type parameter. Previously, the generated code could not be
  parsed.

- A type deriving `Epserde` can have a field whose type has additional bounds
  for serialization, such as those given by `#[epserde(bound(ser = "..."))]`.

- The validation code generated by the derive macro for zero-copy types cannot
  call methods of traits in the scope of the type in place of those of the
  standard library with the same name, so that invalid values are never
  accepted.

## [0.13.4] - 2026-12-17

### Improved

- The trait `PadTo` has a custom diagnostic, so a field of a zero-copy type
  whose type is not zero-copy yields a readable error.

### Fixed

- Checked full-copy deserialization of a zero-copy value with padding passed
  to the reader a buffer whose padding bytes were uninitialized, which was
  undefined behavior if the reader read the buffer before filling it. Vectors
  were not affected.

## [0.13.3] - 2026-12-17

### New

- Safe serialization and deserialization: new methods of `Serialize` and
  `Deserialize`, whose names end with `_checked`, are available for types
  implementing the unsafe trait `Checkable`, which all standard types and all
  types deriving `Epserde` implement (provided that the types of their fields
  do). Values of types with invalid bit patterns (`bool`, `char`, nonzero
  integers, and enums) are validated, also when they are zero-copy data
  referenced in place by ε-copy deserialization, and strings are validated as
  UTF-8. Memory usage is proportional to the length of the input, also when the
  input contains corrupted lengths (apart from a few pathological cases). Memory
  mapping a file remains unsafe, but its only safety requirement is that the file
  is not modified while it is mapped. The methods require the new feature
  `checked`, which is enabled by default.

- The unsafe methods of `Serialize` and `Deserialize` have new names ending with
  `_unchecked` (e.g., `deserialize_eps_unchecked`); the names without suffix are
  deprecated. To fix the deprecation warnings, add `_unchecked` to the names to
  keep the current behavior, or `_checked` to use the safe methods.

- New attributes assert properties of a type at compile time:
  `#[epserde(checkable)]` asserts that the type implements `Checkable`;
  `#[epserde(no_padding)]` that it has no padding, so its values are serialized
  without copying them; `#[epserde(no_bit_scan)]` and `#[epserde(no_utf8_scan)]`
  that checked deserialization does not validate in linear time sequences of
  zero-copy values, or strings, respectively. The macros `assert_checkable!`,
  `assert_no_padding!`, `assert_no_bit_scan!`, and `assert_no_utf8_scan!` make
  the same assertions on given types.

- Types with hand-written (de)serialization code can implement `Checkable`,
  defining its constants with the macro `checkable_constants!`, given the types
  they rely upon.

- The examples (in the README and in the examples directory, which now require
  the features `derive` and `checked`) use the checked methods, except for those
  illustrating the unchecked ones.

- `DeserInner` has a new method `eps_align_of`, which returns a sufficient
  alignment for the ε-copy deserialization of a type. The default
  implementation returns the value of `align_of`, which might be insufficient,
  so manual implementations of `DeserInner` should implement the method, too;
  the default implementation will be removed in the next breaking release. The
  methods loading data into memory (e.g., `load_mem_checked` and
  `load_mmap_checked`) use it to support types with any alignment, whereas
  previously they might have returned an error for types with an alignment larger
  than 64 bytes, or than the size of a page, respectively.

- `CopyType` has a new constant `ANY_BITS` and a new method
  `is_valid_bits`, with default implementations, which checked deserialization
  uses to validate zero-copy values; `is_valid_bits` validates a sequence of
  values at once, and the implementations for `bool`, `char`, and nonzero
  integers have no branches, so the compiler can vectorize them, depending on
  the type, on the target, and on the optimization level.

- `CopyType` has a new constant `NO_PADDING` and a new method `clear_padding`,
  and `WriteWithNames` has a new method `write_values`, all with default
  implementations, which serialization uses to replace padding bytes with zeros
  (see below). Manual implementations of `CopyType` for zero-copy types with
  padding should define `NO_PADDING` and `clear_padding`.

- `ReadWithPos` has a new provided method `is_checked`, and `deser::Error` has
  new variants `InvalidValue` and `InvalidUtf8`, reported by checked
  deserialization, and `FullCopyUnsupported`, which hand-written code can return
  for types that cannot be full-copy deserialized. The new constructors
  `SliceWithPos::new_checked` and `ReaderWithPos::new_checked` create backends
  in checked mode, for hand-written deserialization code creating a backend
  (e.g., for part of its input).

### Changed

- `epserde` now requires exactly the version of `epserde-derive` released with
  it, as the generated code might need items of `epserde` introduced by the same
  version. If you update `epserde-derive` to 0.13.3, update `epserde`, too.

- The padding bytes of zero-copy types are now written as zeros, so serializing
  the same value always yields the same bytes. The format is unchanged, but the
  serialization of zero-copy types with padding can be up to twice as slow, as
  their values are copied; types without padding are not affected. The attribute
  `#[epserde(no_padding)]` asserts that a type has no padding.

### Improved

- The traits `CopyType`, `SerInner`, and `DeserInner`, and the helper traits
  dispatching sequences, have custom diagnostics, so using a type not supported
  by ε-serde, also as the element type of a sequence, yields readable errors.

- Deserialization, both full-copy and ε-copy, of primitive types, and of the
  standard types containing them (e.g., ranges and options), is faster.

### Fixed

- The methods reading or loading data into memory (e.g., `read_mem` and
  `load_mmap`, in their checked and unchecked variants) report an error if the
  data is truncated; previously, if just the last few bytes were missing, they
  were replaced by zeros, yielding a wrong value.

- ε-serde can be compiled without the `std` feature for targets without atomic
  pointers (e.g., `thumbv6m-none-eabi`), on which `Arc` is not available.

- Serializing zero-copy types with padding no longer reads the padding bytes,
  which are uninitialized: this was undefined behavior, and the previous content
  of the memory holding the values could be written to the serialized data.

- Deriving `Epserde` on an enum without variants no longer fails to compile.

- The methods loading a file into memory (`load_mem` and `load_mmap`, in their
  checked and unchecked variants) work also with pipes and special files
  reporting a length of zero (e.g., `/dev/stdin` or files in `/proc`), whose
  content is read into memory until the end of the file.

- The methods loading or mapping a file obtain its length after opening it, so
  they work correctly also if the file is concurrently replaced by another one.

- The methods storing to a file report the errors of the last write also if a
  hand-written implementation of `Serialize` does not flush its writer.

- Deriving `Epserde` on an enum with named fields no longer causes
  `uncommon_codepoints` warnings with recent compilers.

## [0.13.2] - 2026-10-12

### New

- Function pointers `fn(A1, …, An) -> R` with up to 12 arguments, whose
  argument and return types may be unsized, now implement `TypeHash`, so that
  they can be used in a `PhantomData`. In particular, `PhantomData<fn() -> T>`
  is the idiomatic marker for a type that does not own a `T`: it is `Send` and
  `Sync` whatever `T` is, and `T` can be unsized.

### Changed

- The optional `mem_dbg` dependency is now controlled by an explicit `mem_dbg`
  feature, which implies `std`, as the `mem_dbg` derive macros emit code
  requiring the standard library; `std` keeps enabling `mem_dbg`, so the two
  features enable each other. The `mmap` feature now implies `std`, as
  `mmap-rs` requires the standard library. Previously, enabling `mmap` or
  `mem_dbg` without `std` did not compile; now every feature compiles in
  isolation.

- The `std` features of `anyhow` and `thiserror` are now enabled only by the
  `std` feature of ε-serde, so `no_std` builds no longer depend on the
  standard library.

- `deser_eps_slice_zero` now returns `deser::Error::CapacityOverflow`, rather
  than `deser::Error::ReadError`, when the product of the length prefix and
  the element size overflows `usize`, consistently with `deser_full_vec_zero`.

- `ReaderWithPos` now returns `deser::Error::ReadError` when its position would
  overflow `usize`, consistently with `WriterWithPos`; previously, the position
  wrapped around (panicking in debug builds).

### Improved

- The bound `SerInner` on the type parameter of `WriteWithNames::write_bytes`,
  the bound `DeserInner` on the `DeserHelper<Zero>` implementations for
  vectors, boxed slices, and arrays, and the bound `SerInner` on the
  `SerHelper<Deep>` implementation for slices have been removed, as they are
  implied by `ZeroCopy` and `DeepCopy`, respectively.

### Fixed

- `MemCase<S>` and `Owned<T>` now implement `AsRef<A>` also for unsized `A`,
  so that, for example, a `MemCase<Vec<T>>` implements `AsRef<[T]>`; the
  implicit `Sized` bound on `A` made the implementations unusable for slices
  and strings.

- The published crates now include the license files.

- docs.rs now builds the documentation with all features enabled.

## [0.13.1] - 2026-07-23

### Changed

- License is now MIT or Apache.

## [0.13.0] - 2026-07-10

### New

- A type parameter can be declared phantom throughout the type with the
  type-level `#[epserde(phantom(T, …))]` attribute: every occurrence of the
  listed parameters in field types must be inside a `PhantomData`; neither
  `SerType` nor `DeserType` substitutes them, and no `SerInner`/`DeserInner`
  bounds are emitted for them, so they can be instantiated with
  non-serializable types such as `str`.

- `PhantomData<T>` is now handled natively by the derive: `T` is substituted
  inside the phantom slot of the deserialization type, so a parameter that
  appears both in a `PhantomData` field and elsewhere stays consistent.

- `PhantomDeserData` is deprecated since 0.13.0 in favor of plain
  `PhantomData`; note that the migration changes the type hash.

- Also mutable references to slices can be now serialized.

- Much better diagnostic for violations of ε-copy stability.

- Support for `Result`.

### Changed

- Major design change: ε-copy deserialization is always propagated through
  fields (used to stop at fields whose type is not a parameter). The old
  behavior can be obtained by decorating the field with
  `#[epserde(force_full_copy)]`. The new design opens the possibility for type
  replacement inside fields whose type is not a parameter (e.g., `S<A>([A; 3])`
  can have `Vec<usize>` as a parameter, getting the deserialization type
  `S<&[usize]>`).

- `TypeHash` and `AlignHash` now are computed using SHA-256 (the major version
  of the file format has been bumped).

- Renamed the `AlignTo` trait to `PadTo`, and its method `align_to` to
  `pad_to`: the value is the power-of-two boundary to which serialized
  zero-copy data is padded, and the previous name was too easily confused
  with `std::mem::align_of`, which is a different quantity (references need
  `align_of`; the stream is padded to `pad_to`).

- A type parameter can be pinned to full-copy deserialization across the whole
  type with the type-level `#[epserde(full_copy(T, …))]` attribute.

- Unrecognized field-level `#[epserde(...)]` keys are now rejected at derive
  time (previously they were silently ignored); the only valid field-level key
  is `force_full_copy`.

- "Replaceable" (type parameter) and "irreplaceable" are now "ε-copy" and
  "full-copy".

- `TypeHash` now uses a fully-qualified name for user-defined types.
  This will break the serialization format in all practical cases.
  Hence, the major revision of the file format was bumped.

- The `TypeHash` of a type with const parameters now also hashes the type of
  each const parameter (so that parameters differing only in type, such as
  `const N: u8` and `const N: u32`, no longer collide) and length-delimits each
  const value with the size of its type (so that the concatenated values of
  several const parameters cannot be reinterpreted as a different split). This
  changes the type hash of every type with const parameters.

- Deserialization no longer validates `NonZero*`, `char`, or `String` values
  (previously the full-copy paths, and the ε-copy paths of scalar values,
  panicked on invalid data), and `bool` is no longer coerced (previously any
  nonzero byte deserialized as true): all deserialization now uses unchecked
  conversions, making the safety contract uniform (deserialized data must
  come from a correct serialization).

- The serialization helpers `ser_zero`, `ser_zero_unchecked`, `ser_slice_zero`,
  and `ser_slice_deep`, the method `WriteWithNames::write`, and the
  deserialization helpers `deser_full_vec_deep` and `deser_eps_vec_deep` are
  now `unsafe`, closing safe paths to the operations that the
  `Serialize`/`Deserialize` contracts gate.

- `ser::Error` and `deser::Error` are now `#[non_exhaustive]`; the new
  variants `ser::Error::IoError` and `deser::Error::IoError`, available with
  the `std` feature, carry the underlying `std::io::Error` of the writer or
  reader; `deser::Error::FileOpenError` is now used by all convenience
  methods and its message has been fixed.

- A corrupted or truncated length prefix claiming an implausible capacity now
  returns the new `deser::Error::CapacityOverflow` variant instead of panicking
  or aborting inside the allocator, so all header-valid corruption is reported
  as a recoverable error.

- The `AlignHash` of `Option`, `Bound`, `ControlFlow`, and `Result` now
  forwards the alignment hash of their payload types, so cross-architecture
  layout mismatches of zero-copy payloads are detected; the alignment hash of
  `RangeInclusive` no longer includes a `bool` that is never serialized. This
  breaks the serialization format for `Option`, `Bound`, `ControlFlow`, and
  `RangeInclusive`.

- The `AlignHash` of a deep-copy enum now hashes each field with a fresh zero
  offset, mirroring deep-copy structs, since every field is realigned in the
  stream; previously the offset accumulated across the fields of a variant
  (and across variants). This breaks the serialization format for deep-copy
  enums with zero-copy fields.

- `SliceWithPos::skip` can now return an error.

- The `TypeHash` of a zero-copy enum now includes its discriminant values,
  since such an enum is (de)serialized as raw bytes and re-numbering its
  variants changes the encoding. For a fieldless enum, every variant's
  discriminant is hashed as its cast integer value; for a data-carrying enum
  (which cannot be cast), every variant's resolved running discriminant is
  hashed (the last explicit discriminant expression, evaluated in the enum's
  scope, plus the number of variants since). In both cases a change in the
  value of a named constant used as a discriminant is detected, and
  equivalent spellings of the same value (implicit or explicit, literal or
  named constant) hash equal. This makes such changes a detectable type-hash
  mismatch rather than a silent mis-decode, and breaks the serialization
  format for all zero-copy enums.

- `BuildHasherDefault` is now classified as deep-copy, making sequences of it
  serializable (it is not `Copy`, so it could never satisfy the zero-copy
  bound).

- `SerIter` now documents that serialization consumes the iterator; it stops
  writing at the declared length when an iterator under-reports its length;
  its deep-copy path now records per-item schema entries; `SerIter::new` is
  now `const`; and spurious derived trait bounds on its phantom parameter have
  been removed (the `Clone`, `PartialEq`, `Eq`, and `Default` implementations
  were dropped, and `Debug` is now bounded only on the iterator).

- `AlignedCursor::new` and `AlignedCursor::set_position` are now `const`;
  read-only accessors no longer require `Default + Clone`; a zero-sized
  alignment type is now rejected at compile time; the `no_std` `write_all` now
  honors all-or-error semantics, returning an error instead of silently
  truncating at the `usize::MAX` length limit; and the `no_std` `read_exact`
  no longer overflows on positions near `usize::MAX`. Reading or writing
  zero bytes at a position past the end now succeeds without any effect (in
  particular, an empty write no longer extends the cursor length), matching
  the standard `read_exact`/`write_all` contracts on both the `std` and
  `no_std` implementations.

- `MemCase::encase` has been moved so that type inference works: it no longer
  needs a turbofish.

- Header checking now reads the serialized type name as raw bytes with lossy
  UTF-8 conversion, as it is diagnostic data coming from a possibly foreign
  file; the name kept for diagnostics is capped at 8192 bytes, so a hostile
  length prefix can no longer drive an unbounded allocation; the
  deserializing type's names are no longer allocated on the success path.

- Stream alignment now writes padding in chunks rather than one byte at a
  time.

- `Schema::debug` has been renamed `Schema::to_csv_with_data`, mirroring the
  sibling `Schema::to_csv`.

- The inherent method `MemBackend::as_ref` has been renamed
  `MemBackend::as_bytes`, since it returns `Option<&[u8]>` rather than following
  the `AsRef` convention.

- The `data` and `pos` fields of `SliceWithPos` are now `pub(crate)`; read them
  through the new `SliceWithPos::data` and `SliceWithPos::pos` accessors
  instead. This removes the hazard of setting `pos` inconsistently with `data`.

- Variants of `ser::Error` and `deser::Error` have more precise names (e.g.,
  `AlignHashMismatch` instead of `WrongAlignHash`).

- `epserde_zero_copy` and `epserde_deep_copy` are no longer available.

- `AlignedCursor` now uses sealed types to avoid easy UB.

### Fixed

- The derived `AlignHash` of a zero-copy struct or enum now advances the
  running offset past the whole type (by its size) rather than leaving it at
  the end of the last field (struct) or the last variant's extent (enum). When
  such a type was a non-final field of a parent zero-copy type, the following
  field's alignment padding was hashed at a stale offset (the struct omitted
  trailing padding; the enum reflected only the last variant), which could hide
  a cross-architecture layout difference (an `AlignHash` false-negative).
  Round-trips of the same type were never affected, and the ε-copy path already
  re-checks real alignment before forming any reference.

- Fixed alignment issues with zero-width types: in particular, ε-copy
  deserialization of zero-sized zero-copy types with nonzero alignment
  (e.g., aligned unit structs, `[T; 0]`, and vectors thereof) no longer
  desynchronizes the stream, which could silently corrupt every following
  field.

- The `PadTo` implementation generated for zero-copy enums now imports the
  trait with a fully qualified path, so deriving `Epserde` on such an enum
  compiles also in files that do not import the prelude.

- Fixed a few possible UB soundness issues and leaks when I/O errors happen
  during (de)serialization; in particular, `MemCase`-producing methods no
  longer leak the memory backend if ε-copy deserialization fails or panics,
  and array deserialization no longer leaks initialized elements if an
  element deserialization panics.

- Now we read correctly attributes like `#[repr(C, align(N))]`, and the
  contribution of such attributes to the alignment hash is normalized.

- Serializing an exhausted `RangeInclusive` now correctly returns an error,
  as the range cannot be deserialized.

- The `TypeHash` of `Vec<T>` was the same as that of `Box<[T]>`, which would
  have made them equivalent as parameters in `PhantomData`.

- The derive macro no longer requires a spurious `DeepCopy` bound on a type
  parameter that occurs only inside a `PhantomData` sequence (e.g.,
  `PhantomData<Vec<U>>`) sharing a field with an ε-copy sequence.

- The derive macro no longer breaks on an enum named-variant field called
  `backend`, and now recognizes `::core::marker::PhantomData` written with a
  leading path separator.

- `#[derive(TypeInfo)]` on generic zero-copy types no longer requires
  `SerInner` bounds on the type parameters.

- Homogeneous tuples now forward `IS_ZERO_COPY` from their element type
  instead of hardcoding `true`.

- `ser::Error` now exposes the underlying I/O error as the `source()` of its
  `FileOpenError` variant.

- A corrupted or truncated length prefix claiming an implausible capacity now
  returns the new `deser::Error::CapacityOverflow` variant instead of panicking
  or aborting inside the allocator, so all header-valid corruption is reported
  as a recoverable error.

## [0.12.6] - 2026-04-02

### Fixed

- No more warnings for `mem_size_flat`.

## [0.12.5] - 2026-03-26

### New

- `*const T` now implements `TypeHash`, making it possible to use the
  expression in tuples in a `PhantomData` when `T` is unsized.

### Fixed

- Fixed error message for usage of `epserde_zero_copy`.

## [0.12.4] - 2026-03-17

### New

- It is now possible to add bounds to the serialization and deserialization
  types. This is particularly useful with associated types, as it makes it
  possible, for example, to pin them in the deserialization type so that they
  are identical to the original type.

- Better attribute names `epserde(zero_copy)` and `epserde(deep_copy)`.

### Fixed

- Too large files now generate an error on 32-bit architectures.

- Fixed regression tests and pinned them to known architectures.

## [0.12.3] - 2026-03-07

### Changed

- Removed dependency from `common_traits`.

## [0.12.2] - 2026-02-20

### New

- Covariance-checking macros for leaner code and custom-implementation
  support.

### Improved

- All `__check_covariance` implementations are now `#[inline(always)]`.

### Changed

- `__check_field_covariance` has been renamed `__check_type_covariance`.

## [0.12.1] - 2026-02-17

- Covariance-checking infrastructure makes undefined behavior from `MemCase`
  impossible, unless implementors use an unsafe bypass. This removes one of
  the possible sources of undefined behavior in deserialization.

## [0.12.0] - 2026-02-11

### Changed

- Removed old attributes `zero_copy` and `deep_copy` as they were deprecated in favor of
  `epserde_zero_copy` and `epserde_deep_copy` in 0.10.4.

- Updated `mmap-rs` dependency to 0.7.0 and `mem_dbg` to 0.4.0.

### Fixed

- What were previously panics in the derive code are now proper compiler
  errors.

- Several bug fixes, in particular the deserialization of `ControlFlow`.

- The `AlignHash` implementation for ranges has been fixed. This might
  cause some serialized files to be no longer deserializable.

- The `AlignHash` of `Option` and `ControlFlow` has been made into a no-op,
  as it should. This might cause some serialized files to be no longer
  deserializable.

- The `Send`/`Sync` bounds for `MemCase` are now on the deserialization
  type and not on the deserialization type.

## [0.11.5] - 2025-12-19

### Changed

- Removed dependency on `maligned`. The internal types `Aligned16` and
  `Aligned64` have been reimplemented directly in this crate.

## [0.11.4] - 2025-11-03

- Added missing `TypeHash` implementations for references to `str` and slices.

- Added support for `std::hash::DefaultHash` and
  `core::hash::BuildHasherDefault`.

- Removed useless lifetime from `SerIter`.

## [0.11.3] - 2025-10-21

### Changed

- `SerIter` now is generic over iterators whose items implement `Borrow<T>`,
  rather than `&T`.

### Fixed

- Fixed `mmap` dependency to 0.6.

## [0.11.2] - 2025-10-21

### Fixed

- Added missing `CopyType` to `&str` and references to slices.

- Relaxed `mmap` dependency to >= 0.6, <= 0.7.

## [0.11.1] - 2025-10-16

### Changed

- Updated `mmap` dependency.

## [0.11.0] - 2025-10-15

### New

- Thanks to const blocks, the previous runtime check for a deep-type type being
  a candidate for zero-copy is now a static assertion. This is a significant
  improvement, but it requires a major release as previous code might not
  compile anymore.

## [0.10.4] - 2025-09-30

### New

- The attributes `zero_copy` and `deep_copy` were dangerously commonly named,
  and they have been replaced by `epserde_zero_copy` and `epserde_deep_copy`.
  The old names are still supported but deprecated, and will be removed in a
  future release. There are deprecation warnings, but unfortunately for the time
  being they will only appear on nightly.

### Changed

- Revamped examples; new `schema` feature for enabling schema printing.

## [0.10.3] - 2025-09-26

### Fixed

- Removed usage of `is_multiple_of`.

## [0.10.2] - 2025-09-26

### Fixed

- Restored previous type hash of string (only for use with `PhantomData`).

- Added back previous type hashes for `str` and `[T]` for use with
  `PhantomData`.

- Revised bound propagation (again).

- Renamed `MaxSizeOf` to `AlignTo` as it includes results from
  `std::mem::align_of` (renamed again to `PadTo` in 0.13.0).

### Changed

- The indices of ranges and bounds from the standard library can now be
  deep-copy.

## [0.10.1] - 2025-09-25

### Fixed

- Fixed type hash of strings.

## [0.10.0] - 2025-09-25

### New

- New delegations of standard-library traits to `MemCase`; in particular,
  `AsRef` and `Deref` are back, but with a slightly different semantics, as
  the implementation `Deref` for `MemCase<S>` has target
  `S::DeserType<_>::Target`, and analogously for `AsRef`.

- New strategy for `MemCase::encase`, which uses a transparent wrapper `Owned`
  to bring back the original functionality.

- New `SerType` type alias, analogous to `DeserType`.

- Major internal code restructuring: `TypeHash`/`AlignHash`/`PadTo` are now
  computed on the serialization type, not on the serializing type.

- New convenience serialization implementation for `&str`, in the same vain as
  that for `&[T]`.

### Changed

- Major disruptive change: vectors and boxed slices have now the same
  serialization type. This makes them interchangeable at will in
  (de)serialization, which is an extremely useful feature. Unfortunately, old
  instances with ε-copy type parameters whose concrete type is a vector
  will no longer be deserializable. The same happens for `String` and
  `Box<str>`.

- `CopyType` is now unsafe as there is no way to check a type contains
  no references.

- `repr` attributes are now sorted lexicographically. This change was
  necessary as the order of such attributes is irrelevant, but it might make
  impossible to deserialize old instances whose type specifies `repr` attributes
  in a different order.

- A few `TypeHash`/`AlignHash` implementation that were not really necessary
  have been removed.

### Fixed

- The `nostd` feature now works.

## [0.9.0] - 2025-09-17

### New

- Major disruptive change: `MemCase` does not implement `Deref` and `AsRef`
  anymore, as such implementations led to undefined behavior. Instead, `MemCase`
  provides an `uncase` method that returns a reference to the deserialization
  type, similarly to the `Yoke` crate. This is a major change as all code using
  `MemCase` must be updated. In particular, accessing the underlying structure
  requires a call do `uncase`, similarly to what happens with the `Borrow` and
  `AsRef` traits, and it is no longer possible to pass a `MemCase` as type
  parameter when the trait bound is `Deref` or `AsRef` to the underlying type.
  Moreover, `encase` still exists, but it accepts only types implementing
  `DeserInner` and whose deserialization types is `Self`. Using a
  structure of type `S`and a `MemCase<S>` interchangeably now requires
  implementing the same traits in both cases. For some elaboration, see the
  `MemCase` documentation.

- New `read_mem` and `read_mmap` methods that work like `load_mem` and
  `load_mmap` but accept any `Read` implementation and a length instead of file
  paths. They make writing unit tests involving `MemCase` much easier.

- We now generate a syntax error for types with lifetimes and where clauses
  (which never supported in the first place).

- There is now support for serializing references, and support by erasure
  for `Box`, `Rc`, and `Arc` in the `pointer` module.

### Changed

- All serialization and deserialization methods are now unsafe. See their
  safety section for more information.

- All deserialization helper methods handling zero-copy types are also unsafe.
  This change is necessary because such methods can deserialize uninhabited
  types.

- The `TypeHash` of tuples has changed as it was ambiguous. If you
  serialized a structure using tuples, it will be no longer deserializable.

### Fixed

- ε-copy deserializing slices of zero-width zero-copy types now works.

- ε-copy deserialization of primitive types will return an error on EOF
  instead of panicking.

- Since the beginning, associated (de)serialization types of zero-copy
  types where built by the derive code using associated (de)serialization
  types of their generic type parameters, but this is not correct and does
  not always work, as the associated (de)serialization type of zero-copy
  type is just `Self`.

- Trait bounds for `TypeHash`, `AlignHash` and `PadTo` were generated
  incorrectly.

## [0.8.0] - 2025-03-03

### New

- The ReprHash (now AlignHash) of arrays was wrong and could have led to data
  corruption. As a result, some serialized file might return an alignment
  error.

- The implementation for tuples was broken because it assumed that the memory
  layout would have been the same of the source layout. We now just support
  tuples of zero-copy identical types up to size 12, and `TypeHash` for generic
  tuples up to size 12 to help with the idiom `PhantomData<(T, U)>`. For the
  other cases, it is necessary to create a `repr(C)` tuple newtype. Note that up
  to ε-serde 0.7.0 we provided an erroneous implementation for mixed zero-copy
  types. If you serialized a structure using such a tuple, it will be no longer
  deserializable.

- You can now serialize exact-size iterators that will be deserialized as
  vectors, making it possible to save incrementally structures larger
  than the available memory.

## [0.7.0] - 2025-02-18

### New

- Now `SerInner` inner has an associated type `SerType` that is used to
  write the file header. This is done so `Data<&[u32]>` can be conveniently
  serialized as if it were `Data<Vec<u32>>`. There is no change in the file
  format.

## [0.6.3] - 2025-02-07

### New

- Memory-mapping can be disabled using the `mmap` default feature.

## [0.6.2] - 2025-02-07

### Improved

- Added missing implementation of `TypeHash`, `ReprHash`, `PadTo`,
  `SerInner`, `DeserInner` for `Range`, `RangeFrom`, `RangeFull`,
  `RangeInclusive`, `RangeTo`, `RangeToInclusive`, `Bound`, `ControlFlow`.

### Fixed

- The return type of `Deserialize::load_full` is how an `anyhow::Result`,
  analogously to the other `load` functions.

## [0.6.1] - 2024-06-03

### Fixed

- Added missing implementation of PadTo for PhantomData.

## [0.6.0] - 2024-06-03

### Changed

- Updated MemDbg to 0.2.1.

### Fixed

- Added const generic parameters values and names to type hash. Note that
  this change will invalidate type hashes for structures with generic
  constants.

- Fixed handling of zero-sized zero-copy structs eps_deserialization.

## [0.5.1] - 2024-03-18

### Changed

- Added MemDbg, MemSize, and Debug to most structs.

### Fixed

- Renamed the lifetime `'a` in derives to `deser_eps_inner_lifetime`
  to avoid clashes.

## [0.5.0] - 2024-03-18

### Changed

- `util` -> `utils` to follow new guidelines.
