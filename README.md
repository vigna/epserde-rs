# ε-serde

[![crates.io](https://img.shields.io/crates/v/epserde.svg)](https://crates.io/crates/epserde)
[![docs.rs](https://docs.rs/epserde/badge.svg)](https://docs.rs/epserde)
[![rustc](https://img.shields.io/badge/rustc-1.85+-red.svg)](https://rust-lang.github.io/rfcs/2495-min-rust-version.html)
[![CI](https://github.com/vigna/epserde-rs/actions/workflows/rust.yml/badge.svg)](https://github.com/vigna/epserde-rs/actions)
![license](https://img.shields.io/crates/l/epserde)
[![downloads](https://img.shields.io/crates/d/epserde)](https://crates.io/crates/epserde)
[![coveralls](https://coveralls.io/repos/github/vigna/epserde-rs/badge.svg?branch=main)](https://coveralls.io/github/vigna/epserde-rs?branch=main)

ε-serde is a Rust framework for ε-_copy_ *ser*ialization and *de*serialization:
when you deserialize your data, you get back your own types, with the methods
you wrote for them, and this happens almost instantly, even in the case of large
data structures mapped into memory from disk.

## ε-serde at a glance

Here is a structure storing a DNA sequence and the positions of each of the four
bases. Its method finds the next occurrence of the base at a given position:

```rust
use epserde::prelude::*;

#[derive(Epserde)]
struct Dna<A, B: DeepCopy> {
    seq: A,      // The sequence, as ASCII letters
    pos: [B; 4], // The positions of A, C, G, and T, in increasing order
}

impl Dna<Vec<u8>, Box<[usize]>> {
    fn new(seq: &str) -> Self {
        let pos = ['A', 'C', 'G', 'T']
            .map(|base| seq.match_indices(base).map(|(i, _)| i).collect());
        Dna { seq: seq.into(), pos }
    }
}

impl<A: AsRef<[u8]>, B: DeepCopy + AsRef<[usize]>> Dna<A, B> {
    /// Returns the next position with the same base as position `i`.
    fn next(&self, i: usize) -> Option<usize> {
        let base = "ACGT".find(self.seq.as_ref()[i] as char)?;
        let pos = self.pos[base].as_ref();
        pos.get(pos.partition_point(|&p| p <= i)).copied()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Build the structure, use it, and store it
    let dna = Dna::new("GATTACA");
    assert_eq!(dna.next(1), Some(4));
    let file = std::env::temp_dir().join("dna");
    dna.store(&file)?;

    // Load it: a single sequential read brings the whole file into memory,
    // five references are set, and you have a Dna again, with its method
    let dna = <Dna<Vec<u8>, Box<[usize]>>>::load_mem(&file)?;
    assert_eq!(dna.uncase().next(1), Some(4));

    // Or map it: data is read from disk only when you use it, so even a huge
    // file is ready instantly (this is the only unsafe operation, as nobody
    // must modify the file while it is mapped)
    let dna = unsafe { <Dna<Vec<u8>, Box<[usize]>>>::mmap(&file, Flags::empty())? };
    assert_eq!(dna.uncase().next(1), Some(4));
    Ok(())
}
```

You write the method `next` once, and you call it on the structure you build, on
the one you load, and on the one you map: they are all instances of `Dna`.

The trick is in the type parameters. You store a `Dna<Vec<u8>, Box<[usize]>>`,
and you get back a `Dna<&[u8], &[usize]>`: ε-serde has replaced the vector with
a reference to a slice and, going inside the array, it has done the same with
each of the four boxed slices. The references point directly into the serialized
data, which is used as it is: there is nothing to parse, and nothing to rebuild
but the five references. Thus, mapping a few letters or a whole genome takes
essentially the same time, and from then on `next` runs at full speed, as it
follows standard Rust references.

If you need instead a standard structure owning its data, for example because
you want to modify it, the method [`load_full`] gives you back exactly what you
stored, that is, a `Dna<Vec<u8>, Box<[usize]>>`. The data is copied into newly
allocated memory, but this is fast, too, as the content of the vector and of
each boxed slice is read in one shot, rather than one element at a time.

All that is asked of you is to

- derive [`Epserde`];
- use type parameters for the fields that should not be copied;
- write your methods for a trait that both the original and the replaced types
  implement, such as `AsRef<[usize]>`.

The bound [`DeepCopy`] on `B` is necessary because `B` is the type of the
elements of an array: it tells ε-serde that they are not plain data, but have to
be deserialized one by one. If you forget it, ε-serde will help you: the error
you get is

```text
error[E0277]: type parameter `B` must be deep-copy: it occurs as an element of a vector, boxed slice, or array in an ε-copy field
 --> src/main.rs:6:10
  |
6 |     pos: [B; 4], // The positions of A, C, G, and T, in increasing order
  |          ^^^^^^ if `B` were zero-copy, this field would ε-copy deserialize to a slice reference, a type not expressible in the source
  |
  = note: consider restricting type parameter `B` with trait `DeepCopy` (more targeted)
  = note: alternatively, mark the field with `#[epserde(force_full_copy)]`
  = note: alternatively, pin `B` to full-copy with `#[epserde(full_copy(B))]` on the type, which makes `B` full-copy in every field
```

In fact, you can do this even without type parameters: the fields of `Dna` could
be references, that is, `&'a [u8]` and `[&'a [usize]; 4]`, and [another
example](#structures-containing-references) shows how. Such a structure,
however, cannot be loaded with [`load_full`], as nothing would own the data its
references point to.

## Why

Large immutable data structures need time to be deserialized using the [serde]
approach. A possible solution for this problem is given by frameworks such as
[Abomonation], [rkyv], and [zerovec], which provide _zero-copy_ deserialization:
the stream of bytes serializing the data structure can be used directly as a
Rust structure. In particular, this approach makes it possible to map into
memory an on-disk data structure, making it available instantly. It also makes
it possible to load the data structure in a memory region with particular
attributes, such as transparent huge pages on Linux. Even when using standard
memory, load and deserialization happen much faster as the entire structure can
be loaded with a single sequential read.

ε-serde has the same goals as the zero-copy frameworks above, but what you get
back is your own type.

## How

Since in these data structures typically most of the data is given by large
chunks of memory in the form of slices or vectors, at deserialization time one
can build quickly a proper Rust structure whose referenced memory, however, is
not copied. We call this approach _ε-copy deserialization_, as typically a
minuscule fraction of the serialized data is copied to build the structure.

The deserialized structure has essentially the same type as the one you
serialized, except that some type parameters are replaced (e.g., vectors become
references to slices), so you can use on it the methods you wrote for your type.
Moreover, as references are resolved at deserialization time, its performance is
identical to that of a standard, in-memory Rust structure.

We provide procedural macros implementing serialization and deserialization
methods, basic (de)serialization for primitive types, vectors, etc., convenience
memory-mapping methods based on [mmap_rs], and a [`MemCase`] structure that
couples a deserialized instance with its backend (e.g., a slice of memory or a
memory-mapped region). A [`MemCase`] can also contain an owned instance (see
[`encase`] and [`MemOwned`]), making
it possible to use the same code for both owned and, say, memory-mapped
instances.

## Pros

- **You get back your own type.** The instance you get by deserialization has
  essentially the same type as the one you serialized, except that type
  parameters will be replaced by their deserialization type (e.g.,
  vectors will become references to slices). This is not the case with [rkyv],
  which requires you to reimplement all methods on a new, different
  deserialization type, in which, in particular, all primitive types are
  replaced with [rkyv]'s endianness-specific counterparts. Note that the
  reimplementation is not a mere delegation: all methods taking or returning a
  reference to a substructure must be rewritten to use the deserialization type
  of the substructure.

- **Deserialization is almost instant**, with minimal allocation, provided that
  you designed your type following the ε-serde guidelines or that you use
  standard types.

- **There is no access overhead.** The structure you get by deserialization has
  exactly the same performance as the structure you serialized. This is not the
  case with [zerovec] or [rkyv], which have to resolve relative addressing.

- **You can safely deserialize untrusted data.** Whatever the input, the
  [checked methods](#checked-and-unchecked-methods) return a valid
  value, return an error, or panic. If the data comes from a correct
  serialization, you can avoid the cost of validation using the unchecked
  methods.

- **You can serialize instances larger than the available memory**, and later
  map them into memory, as you can serialize instances containing references to
  slices, or even exact-size iterators, and they will be deserialized as if you
  had written a vector.

- **You can deserialize from read-only media**, as all dynamic information
  generated at deserialization time is stored in newly allocated memory. This is
  not the case with [Abomonation].

## Cons

These are the main limitations you should be aware of before choosing to use
ε-serde:

- Your types cannot be recursive. For example, you cannot use ε-serde on a tree,
  whether its children are references or boxes. Moreover, types containing
  references support ε-copy deserialization only, and the references must be to
  zero-copy values, to slices of them, or to strings (see [this example]).

- While we provide procedural macros that implement serialization and
  deserialization, they require that your type is written and used in a specific
  way for ε-copy deserialization to work properly; in particular, the fields you
  want to ε-copy must contain type parameters, or be references. The type
  parameters must implement [`Deser`], which associates with them a
  [deserialization type] that will replace them. For example, we provide
  implementations for `Vec<T>`/`Box<[T]>`, where `T` is zero-copy, or
  `String`/`Box<str>`, which have deserialization type `&[T]` or
  `&str`, respectively. Vectors and boxed slices whose elements are not
  zero-copy will be deserialized recursively in memory instead.

- After deserialization of an instance of type `T`, you will obtain an instance
  of a deserialization type [`DeserType<'_,T>`], which is just an
  instance of `T` with different values for the type parameters (e.g.,
  `&[usize]` instead of `Vec<usize>`), and which will usually reference the
  underlying serialized data (e.g., a memory-mapped region); hence the need
  for a lifetime. If you need to store the deserialized instance in a field of a
  new structure you will need to couple the instance permanently with its
  backend, which is obtained by putting it in a [`MemCase`] using
  the convenience methods [`DeserializeEps::load_mem`],
  [`DeserializeEps::read_mem`], [`DeserializeEps::load_mmap`],
  [`DeserializeEps::read_mmap`], [`DeserializeEps::mmap`], and their
  unchecked variants.

- You must write `impl` blocks that work both for `T` and for
  `DeserType<'_,T>`. For example, if you have a field of type `Vec<T>`, you will
  get a field of type `&[T]` after deserialization, so you must write your code
  in a way that works for both types (e.g., by using `AsRef<[T]>`).

- The [checked methods](#checked-and-unchecked-methods) validate in
  linear time strings and sequences of zero-copy values whose type has invalid
  bit patterns (e.g., vectors of booleans).

- Serialization copies the values of zero-copy types with [padding] to replace
  the padding with zeros, so it can be up to twice as slow as that of types
  without padding, whose values are written directly from memory.

- The serialized format depends on the endianness and on the pointer width
  (the size of `usize`).

- Sharing is not preserved: ε-serde serializes what references and smart
  pointers point to, so a value reachable through several smart pointers (e.g.,
  two clones of an [`Rc`]) is serialized once for each of them, and
  deserialized as separate values.

- ε-serde is not intended for long-lived archival: any change to a type (e.g.,
  renaming a field, reordering the variants of an enum, or moving the type to
  another module) makes the data serialized before unreadable.

- ε-serde does not guarantee the integrity of the data: the [checked
  methods](#checked-and-unchecked-methods) are safe on any input, but corrupted
  data can be read as a valid value different from the one that was serialized.

## Who

Tommaso Fontana, while working at INRIA under the supervision of Stefano
Zacchiroli, came up with the basic idea for ε-serde, that is, replacing
instances with equivalent references. The code was developed jointly with
Sebastiano Vigna, who came up with the [`MemCase`] and the
[`ZeroCopy`]/[`DeepCopy`] logic. Valentin Lorentz joined later, providing
major improvements in soundness.

## ε-serde by example

The following examples present the features of ε-serde one at a time, starting
from the deserialization of standard types.

### Zero-copy of standard types

Let us start with the simplest case: data that can be zero-copy deserialized. In
this case, we serialize an array of a thousand zeros, and get back a reference
to such an array:

```rust
# use epserde::prelude::*;
let s = [0_usize; 1000];

// Serialize it
let file = std::env::temp_dir().join("array");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t will be inferred--it is shown here only for clarity
let t: &[usize; 1000] =
    <[usize; 1000]>::deserialize_eps(b.as_ref())?;

assert_eq!(s, *t);

// You can derive the deserialization type, with a lifetime depending on b
let t: DeserType<'_, [usize; 1000]> =
    <[usize; 1000]>::deserialize_eps(b.as_ref())?;

assert_eq!(s, *t);

// This is a traditional deserialization instead
let t: [usize; 1000] =
    <[usize; 1000]>::load_full(&file)?;
assert_eq!(s, t);

// In this case we map the file into memory: this is the only unsafe
// operation, as the file must not be modified while it is mapped
let u: MemCase<[usize; 1000]> =
    unsafe { <[usize; 1000]>::mmap(&file, Flags::empty())? };

assert_eq!(s, **u.uncase());

# Ok::<(), Box<dyn std::error::Error>>(())
```

Note how we serialize an array, but we deserialize a reference. The reference
points inside `b`, so there is no copy performed. The call to
[`load_full`] creates a new array instead. The fourth call maps
the data structure into memory, possibly using some [`Flags`], and returns a
[`MemCase`], whose [`uncase`] method yields a reference to the deserialized
instance it contains (here, a reference to the array); moreover, the [`MemCase`]
can be passed to other functions or stored in a structure field, as it contains
both the structure and the memory-mapped region that supports it. Memory mapping
is the only unsafe operation, as the file must not be modified while it is
mapped: in the next examples we use instead [`load_mmap`], which loads
the file into `mmap()`-allocated memory.

The deserialization methods validate the data they deserialize, and they are
those you should use by default; [another
example](#checked-and-unchecked-methods) describes them, together with
their unchecked variants. The documentation of [`Deserialize`] contains a table
of the deserialization methods, with the kind of deserialization they perform,
the source they read from, and the memory containing the result.

All methods return an [`anyhow::Result`], whose error contains a stack trace if
[backtraces are enabled]. The error of ε-serde describing what happened can be
recovered with [`downcast_ref`] (e.g., `error.downcast_ref::<deser::Error>()`):
see the sections on errors of the documentation of [`Serialize`] and
[`Deserialize`].

The type alias [`DeserType`] can be used to derive the deserialization type
associated with a type. It contains a lifetime, which is the lifetime of the
memory region containing the serialized data. A [`MemCase`] owns that
memory, so the lifetime of the instance returned by [`uncase`] is that of the
borrow of the [`MemCase`].

The memory passed to [`deserialize_eps`] must be sufficiently aligned,
as the deserialized structure contains references to it: in general, it is
necessary that its address is a multiple of the constant
[`EPS_ALIGN_OF`] of the type you are deserializing (here,
`<[usize; 1000] as DeserEpsInner>::EPS_ALIGN_OF`), as otherwise you might get
an error. The documentation of [`deserialize_eps`] explains how to obtain such
memory; the methods loading or mapping data into memory, such as [`load_mem`]
and [`load_mmap`], take care of the alignment. For simplicity, in the
examples we use the vector returned by `std::fs::read`, which in practice is
sufficiently aligned for the types we use, but there is no guarantee that it is.

### ε-copy of standard types

Zero-copy deserialization is not that interesting because it can be applied only
to data whose memory layout and size are fixed and known at compile time. This
time, let us serialize a `Vec` containing a thousand zeros: ε-copy
deserialization returns its deserialization type, which is a reference to a
slice.

```rust
# use epserde::prelude::*;
let s = vec![0; 1000];

// Serialize it
let file = std::env::temp_dir().join("vector");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t will be inferred--it is shown here only for clarity
let t: &[usize] =
    <Vec<usize>>::deserialize_eps(b.as_ref())?;

assert_eq!(s, *t);

// This is a traditional deserialization instead
let t: Vec<usize> =
    <Vec<usize>>::load_full(&file)?;
assert_eq!(s, t);

// In this case we load the vector into mmap()-allocated memory
let u: MemCase<Vec<usize>> =
    <Vec<usize>>::load_mmap(&file, Flags::empty())?;
assert_eq!(s, **u.uncase());

// You can even deserialize directly into a boxed slice
// as they are interchangeable with vectors
let t: Box<[usize]> =
    <Box<[usize]>>::load_full(&file)?;
assert_eq!(s.as_slice(), &*t);

# Ok::<(), Box<dyn std::error::Error>>(())
```

Note how we serialize a vector, but we deserialize a reference to a slice; the
same would happen when serializing a boxed slice. In fact, vectors and boxed
slices are entirely interchangeable: you can serialize a vector and deserialize
it as a boxed slice, or vice versa, even when they are fields of a type (given,
of course, that they are the concrete type of a type parameter). The reference
points inside `b`, so very little is copied (in fact, just a pointer and the
length of the slice). All this is because `usize` is a zero-copy type. Note also
that we use the convenience method [`load_full`]; to deserialize from a [`Read`]
data whose size you know, use [`read_full`].

If your code must work both with the original and the deserialized version,
however, it must be written for a trait that is implemented by both types, such
as `AsRef<[usize]>`.

### Zero-copy user-defined structures

You can define your types to be zero-copy, in which case they will work like
`usize` in the previous examples. This requires the structure to be made of
zero-copy fields, to implement [`Copy`], and to be annotated with
`#[epserde(zero_copy)]` and `#[repr(C)]` (which means that you will lose the
possibility that the compiler reorders the fields to optimize memory usage):

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq, Copy, Clone)]
#[repr(C)]
#[epserde(zero_copy)]
struct Data {
    foo: usize,
    bar: usize,
}

let s = vec![Data { foo: 0, bar: 0 }; 1000];

// Serialize it
let file = std::env::temp_dir().join("zero_copy_structs");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t will be inferred--it is shown here only for clarity
let t: &[Data] =
    <Vec<Data>>::deserialize_eps(b.as_ref())?;

assert_eq!(s, *t);

// This is a traditional deserialization instead
let t: Vec<Data> =
    <Vec<Data>>::load_full(&file)?;
assert_eq!(s, t);

// In this case we load the vector into mmap()-allocated memory
let u: MemCase<Vec<Data>> =
    <Vec<Data>>::load_mmap(&file, Flags::empty())?;
assert_eq!(s, **u.uncase());

# Ok::<(), Box<dyn std::error::Error>>(())
```

If a type is not zero-copy, instead, vectors/boxed slices will be always
deserialized into vectors/boxed slices.

If all the fields of a type are zero-copy, but the type has no annotation,
serializing its instances will cause a compilation error. You must annotate the
type with either `#[epserde(zero_copy)]` or `#[epserde(deep_copy)]` to silence
the error.

### User-defined structures with parameters

More flexibility can be obtained by defining types with fields whose types are
defined by parameters. In this case, ε-serde will deserialize instances of the
type replacing its type parameters with the deserialization type.

Let us design a structure that will contain an integer, which will be copied,
and a vector of integers that we want to ε-copy:

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq)]
struct MyStruct<A> {
    id: isize,
    data: A,
}

// Create a structure where A is a Vec<isize>
let s: MyStruct<Vec<isize>> = MyStruct { id: 0, data: vec![0, 1, 2, 3] };
// Serialize it
let file = std::env::temp_dir().join("struct_with_param");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t will be inferred--it is shown here only for clarity
let t: MyStruct<&[isize]> =
    <MyStruct<Vec<isize>>>::deserialize_eps(b.as_ref())?;

assert_eq!(s.id, t.id);
assert_eq!(s.data, Vec::from(t.data));

// This is a traditional deserialization instead
let t: MyStruct<Vec<isize>> =
    <MyStruct<Vec<isize>>>::load_full(&file)?;
assert_eq!(s, t);

// In this case we load the structure into mmap()-allocated memory
let u: MemCase<MyStruct<Vec<isize>>> =
    <MyStruct<Vec<isize>>>::load_mmap(&file, Flags::empty())?;
let u: &MyStruct<&[isize]> = u.uncase();
assert_eq!(s.id, u.id);
assert_eq!(s.data, u.data.as_ref());

# Ok::<(), Box<dyn std::error::Error>>(())
```

The convenience method [`store`] serializes to a file. Note how the
field originally containing a `Vec<isize>` now contains a `&[isize]` (this
replacement is generated automatically). The reference points inside `b`, so
there is no need to copy the field. Nonetheless, deserialization creates a new
structure `MyStruct`, ε-copying the original data. The second call creates a
full copy instead. We can write methods for our structure that will work for the
ε-copied version: we just have to take care that they are defined in a way that
will work both on the original type parameter and on its deserialization type;
we can also use `type` to reduce the clutter:

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq)]
struct MyStructParam<A> {
    id: isize,
    data: A,
}

/// This method can be called on both the original and the ε-copied structure
impl<A: AsRef<[isize]>> MyStructParam<A> {
    fn sum(&self) -> isize {
        self.data.as_ref().iter().sum()
    }
}

type MyStruct = MyStructParam<Vec<isize>>;

// Create a structure where A is a Vec<isize>
let s = MyStruct { id: 0, data: vec![0, 1, 2, 3] };
// Serialize it
let file = std::env::temp_dir().join("struct_with_method");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;
let t = MyStruct::deserialize_eps(b.as_ref())?;
// We can call the method on both structures
assert_eq!(s.sum(), t.sum());

let t = <MyStruct>::load_mmap(&file, Flags::empty())?;
let t: &MyStructParam<&[isize]> = t.uncase();

// t works transparently as a &MyStructParam<&[isize]>
assert_eq!(s.id, t.id);
assert_eq!(s.data, t.data.as_ref());
assert_eq!(s.sum(), t.sum());

# Ok::<(), Box<dyn std::error::Error>>(())
```

It is important to note that the derive code replaces every occurrence of a type
parameter with its (de)serialization type. In the deserialization type, the type
of each field after the replacement must be the type that ε-copy deserialization
returns for the field. For example, the following code will not compile:

```compile_fail
# use epserde::prelude::*;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
#[derive(Epserde, Debug, PartialEq)]
struct MyStructParam<A> {
    id: isize,
    data: A,
    vec: Vec<A>
}
#     Ok(())
# }
```

The error reports that the type parameter `A` must be deep-copy, as it occurs as
an element of a vector: if `A` were zero-copy, the field `vec` would be ε-copy
deserialized as a reference to a slice of `A`, which is not a vector of the
deserialization type of `A`.

Adding a bound on `A` resolves the issue:

```rust
# use epserde::prelude::*;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
#[derive(Epserde, Debug, PartialEq)]
struct MyStructParam<A: DeepCopy> {
    id: isize,
    data: A,
    vec: Vec<A>
}
#     Ok(())
# }
```

Alternatively, when you want a specific field's type to stay verbatim in the
deserialization type (no substitution inside it, full-copy deserialization),
mark that field with the [`#[epserde(force_full_copy)]`
attribute](#pinning-a-field-with-force_full_copy).

Note that adding the bound `A: ZeroCopy` will not work—the derive should replace
`Vec<A>` with `&[A]` in the deserialization type, but that is incompatible
with the syntax of the type (a specific error will be issued).

Replacement happens recursively:

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq)]
struct MyStructRec<A: DeepCopy> {
    data: Vec<A>,
}

// Create a structure where A is a Vec<i32>
let s = MyStructRec { data: vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]] };
// Serialize it
let file = std::env::temp_dir().join("nested_vectors");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;
let t: MyStructRec<&[i32]> = <MyStructRec<Vec<i32>>>::deserialize_eps(b.as_ref())?;

assert_eq!(s.data.len(), t.data.len());
assert_eq!(&s.data[0], t.data[0]);
assert_eq!(&s.data[1], t.data[1]);

# Ok::<(), Box<dyn std::error::Error>>(())
```

Also in this case `A` must be bound by [`DeepCopy`], as it is the type of the
elements of a vector: a zero-copy `A` would make the type
[_unstable_](#stability). The rules governing type replacement are discussed in
the [specification](#specification).

### User-defined deep-copy structures without parameters

When a deep-copy structure has no type or lifetime parameters, there is nothing
to replace in its fields. The derive deserializes every field via the full-copy
path automatically, and the deserialization type is the original type itself.
For example,

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq)]
struct MyStruct(Vec<isize>);

let s = MyStruct(vec![0, 1, 2, 3]);
// Serialize it
let file = std::env::temp_dir().join("struct_without_params");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t is unchanged
let t: MyStruct = <MyStruct>::deserialize_eps(b.as_ref())?;

# Ok::<(), Box<dyn std::error::Error>>(())
```

Note how the field of type `Vec<isize>` remains of the same type. To obtain the
same for a field of a structure with parameters (e.g., a field of type
`Vec<A>`), mark the field with the [`#[epserde(force_full_copy)]`
attribute](#pinning-a-field-with-force_full_copy).

### User-defined zero-copy structures with parameters

For zero-copy types, things are slightly different because type parameters are
not substituted, even if they are the type of a field. So all type parameters
must be zero-copy, except for those appearing only inside a [`PhantomData`]: the
structure must in any case be `Copy` and `'static`. For example,

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct MyStruct<A: ZeroCopy> {
    data: A,
}

// Create a structure where A is an i32
let s: MyStruct<i32> = MyStruct { data: 0 };
// Serialize it
let file = std::env::temp_dir().join("zero_copy_struct_with_param");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// The type of t is unchanged
let t: &MyStruct<i32> =
    <MyStruct<i32>>::deserialize_eps(b.as_ref())?;

# Ok::<(), Box<dyn std::error::Error>>(())
```

Note how the field originally of type `i32` remains of the same type.

### User-defined enum types

Enums are supported, but there are two caveats: first, if you want them to be
zero-copy, they must be `repr(C)`, and thus you will lose the possibility that
the compiler optimizes their memory representation; second, if you have type
parameters that are not used by all variants you must be careful to always
specify the same type parameter when serializing and deserializing. This is
obvious for non-enum types, but with enum types with default type parameters it
can become tricky. For example,

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
enum Enum<T=Vec<usize>> {
    A,
    B(T),
}

// This enum has T=Vec<i32> by type inference
let e = Enum::B(vec![0, 1, 2, 3]);
// Serialize it
let file = std::env::temp_dir().join("enum");
e.store(&file)?;
// Deserializing using just Enum will fail, as the type parameter
// by default is Vec<usize>
assert!(<Enum>::load_full(&file).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

A deep-copy enum is serialized as the index of the variant, written as a
`usize`, followed by the fields of the variant. The names of the variants, in
order, are part of the [type hash], so data serialized before adding, removing,
renaming, or reordering variants cannot be deserialized.

Note that zero-copy enums with fields usually have [padding], as the fields of a
variant might not fill the space reserved to the enum, and that all zero-copy
enums have invalid bit patterns, as their tags must be those of a variant, so
they are validated by the [checked
methods](#checked-and-unchecked-methods).

### Checked and unchecked methods

ε-serde provides two families of deserialization methods, which read the same
format:

- The _checked_ methods (e.g., [`deserialize_eps`]) are safe: whatever the
  input, deserialization returns a valid value, returns an error, or panics.
  These are the methods that you should use by default, and that we use in the
  other examples.

- The _unchecked_ methods, whose names end with `_unchecked` (e.g.,
  [`deserialize_eps_unchecked`]), can be faster, as they perform no validation,
  but they are `unsafe`: they must be used only on data coming from a correct
  serialization.

When serializing there is nothing to validate, so the serialization methods are
always safe.

The checked methods validate the data they deserialize, so corrupted or
malicious data yields an error or a valid value, which might be different from
the one that was serialized (e.g., every sequence of four bytes is a valid
`u32`). Strings are checked to be valid UTF-8; moreover, some types have
_invalid bit patterns_, that is, sequences of bytes that do not represent a
value (e.g., the only valid bytes for a `bool` are zero and one): the values of
such types, which are `bool`, `char`, nonzero integers, enums, and the types
containing them, are validated, also when they are part of zero-copy data.

In this example, we corrupt a Boolean field:

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Point {
    x: u32,
    y: u32,
}

#[derive(Epserde, Debug, PartialEq)]
struct Shape<P> {
    points: P,
    name: String,
    closed: bool,
}

let s = Shape {
    points: vec![Point { x: 0, y: 0 }, Point { x: 1, y: 2 }],
    name: "segment".to_string(),
    closed: false,
};

let file = std::env::temp_dir().join("corrupted_shape");
s.store(&file)?;

// Corrupting the last byte, which is the bool field, yields an error
let mut b = std::fs::read(&file)?;
*b.last_mut().unwrap() = 2;
assert!(<Shape<Vec<Point>>>::deserialize_full(&mut b.as_slice()).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Validating a string, or a vector of values whose type has invalid bit patterns,
takes time linear in its length, also when it is ε-copy deserialized: this
happens, for example, for the field `points` of a `Shape<Vec<bool>>`. On the
contrary, ε-copy deserialization of a `Vec<Point>` takes constant time, as a
`Point` accepts every bit pattern. In any case, memory usage is proportional to
the length of the input, also when the input contains corrupted lengths (apart
from a few pathological cases).

If the data comes from a correct serialization, you can avoid the cost of
validation using the unchecked methods:

```rust
# use epserde::prelude::*;
# #[derive(Epserde, Debug, PartialEq)]
# struct Shape<P> {
#     points: P,
#     name: String,
#     closed: bool,
# }
let s = Shape {
    points: vec![true, false],
    name: "flags".to_string(),
    closed: false,
};

let file = std::env::temp_dir().join("shape_of_flags");
s.store(&file)?;

// SAFETY: the file comes from a correct serialization
let t = unsafe { <Shape<Vec<bool>>>::load_full_unchecked(&file)? };
assert_eq!(t, s);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Asserting properties of types

The cost of serialization and deserialization depends on some properties of
types, such as the presence of [padding] or of invalid bit patterns. You can
assert that a type has a property by means of an attribute:

- `#[epserde(no_padding)]` asserts that the type has no padding, and neither
  have the zero-copy types it contains, so that their values are serialized
  without copying them;

- `#[epserde(no_bit_scan)]` asserts that the checked methods do not _scan_ the
  vectors, boxed slices, and slices of zero-copy values contained in the type,
  that is, that they do not validate their elements, which would take linear
  time; on a zero-copy type, it asserts that the type accepts every bit pattern,
  so that vectors of the type are not scanned;

- `#[epserde(no_utf8_scan)]` asserts that the checked methods do not scan the
  strings contained in the type to check that they are valid UTF-8.

If an assertion does not hold, the compiler will report an error at the
definition of the type, pointing at the offending field, so a modification of
the type (or of the types it contains) cannot invalidate a property by mistake.
For generic types, what depends on the type parameters is checked when a
serialization method or a checked deserialization method is used on an
instantiation.

The macros [`assert_no_padding!`], [`assert_no_bit_scan!`], and
[`assert_no_utf8_scan!`] make the same assertions on given types, such as
instantiations of generic types:

```rust
# use epserde::prelude::*;
// No padding, checked at the definition
#[derive(Epserde, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy, no_padding)]
struct Point {
    x: u32,
    y: u32,
}

// The bool field is checked in constant time, and the string is allowed
#[derive(Epserde, Debug, PartialEq)]
#[epserde(no_bit_scan)]
struct Shape<P> {
    points: P,
    name: String,
    closed: bool,
}

epserde::assert_no_bit_scan!(Shape<Vec<Point>>, Shape<Box<[u64]>>);
```

The [assertions section] of the documentation of the [`checked`] module contains
the details, and the documentation of the procedural macro [`Epserde`] contains
the [list of all attributes].

### (Structures containing) references

ε-serde can serialize references to slices: the serialized data is the same as
that of a vector or of a boxed slice with the same elements, so you can
deserialize it using any of these types. A reference to a slice of zero-copy
values supports ε-copy deserialization only, as a reference cannot own the
elements: for full-copy deserialization, use a vector or a boxed slice.
References to strings behave in the same way with respect to [`String`] and
`Box<str>`. For example,

```rust
# use epserde::prelude::*;
let v = vec![0, 1, 2, 3];
// This is a slice
let s: &[i32] = v.as_ref();
// Serialize it
let file = std::env::temp_dir().join("slice");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// We can ε-copy deserialize using the type of the reference
let t: &[i32] = <&[i32]>::deserialize_eps(b.as_ref())?;

// Or as a vector, which supports full-copy deserialization, too
let t: &[i32] = <Vec<i32>>::deserialize_eps(b.as_ref())?;
let t: Vec<i32> = <Vec<i32>>::load_full(&file)?;
let t: MemCase<Vec<i32>> = <Vec<i32>>::load_mmap(&file, Flags::empty())?;

// Or as a boxed slice
let t: &[i32] = <Box<[i32]>>::deserialize_eps(b.as_ref())?;

// Within a structure
#[derive(Epserde, Debug, PartialEq, Eq, Default, Clone)]
struct Data<A> {
    s: A,
}

let d = Data { s };
// Serialize it
d.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// We can ε-copy deserialize using the type of the reference
let t: Data<&[i32]> = <Data<&[i32]>>::deserialize_eps(b.as_ref())?;

// Or as a vector, which supports full-copy deserialization, too
let t: Data<&[i32]> = <Data<Vec<i32>>>::deserialize_eps(b.as_ref())?;
let t: Data<Vec<i32>> = <Data<Vec<i32>>>::load_full(&file)?;
let t: MemCase<Data<Vec<i32>>> = <Data<Vec<i32>>>::load_mmap(&file, Flags::empty())?;

// Or as a boxed slice
let t: Data<&[i32]> = <Data<Box<[i32]>>>::deserialize_eps(b.as_ref())?;

# Ok::<(), Box<dyn std::error::Error>>(())
```

In the structure `Data` above the reference is the value of a type parameter,
so the same data can be deserialized also with a vector or a boxed slice in its
place. A reference can also be the type of a field: the fields of a structure
can be references to slices of zero-copy values, references to strings, and
references to zero-copy values, provided that their lifetime is a parameter of
the structure. Such a field is ε-copy, and in the [deserialization type] the
lifetime parameter is replaced by the lifetime of the serialized data:

```rust
# use epserde::prelude::*;
#[derive(Epserde, Debug, PartialEq)]
struct View<'a> {
    data: &'a [u8],
    name: &'a str,
    len: usize,
}

let v = View { data: &[0, 1, 2, 3], name: "view", len: 4 };
let file = std::env::temp_dir().join("struct_with_ref");
v.store(&file)?;
let b = std::fs::read(&file)?;
// The deserialization type is View, and its references point inside b
let w: View<'_> = View::deserialize_eps(&b)?;
assert_eq!(v, w);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Like the references it contains, `View` supports ε-copy deserialization only:
it implements [`DeserializeEps`], and invoking [`deserialize_full`] on it is a
compile-time error stating that `&[u8]` does not support full-copy
deserialization. The same happens for every type containing a `View`. The field
`len`, whose type mentions no parameter, is copied, as usual.

The support for references is limited:

- the only references that can be deserialized are `&[T]`, where `T` is
  zero-copy, `&str`, and `&T`, where `T` is a zero-copy type ε-copy deserialized
  as a reference (e.g., a zero-copy structure, a tuple, or an array). The other
  references can only be serialized: their data is that of the value they point
  to, and it must be deserialized using the type of that value (e.g., in place
  of the reference, when the reference is the value of a type parameter). They
  are:
  - references to types ε-copy deserialized by value (e.g., primitive types),
    as their serialized data might not be aligned;
  - references to deep-copy values and to slices of deep-copy values, which are
    not contained in the serialized data;
  - mutable references;

- the lifetime of a reference must be a parameter of the type: a structure
  with a field of type `&'static [u8]` does not compile, as the type of the
  field would be the same in the deserialization type;

- a field of type `Vec<u8>` is read in full also in a structure with lifetime
  parameters, as its deserialization type `&[u8]` is not `Vec<u8>`: to reference
  the serialized data, the type of a field must be a reference, or a type
  parameter.

The traits can also be implemented by hand: the file `struct_with_ref.rs` of
the [`examples` directory] contains the implementations for a structure with a
field of type `&[u8]`, which use the macro [`check_covariance!`] to check at
compile time that the deserialization type is covariant in its lifetime, as
it is necessary to store it in a [`MemCase`].

### (Structures containing) iterators

ε-serde can serialize exact-size iterators. The resulting field can be
deserialized as a vector/boxed slice. In this case we need to wrap the
iterator in a [`SerIter`], as ε-serde cannot implement the serialization traits
directly on [`Iterator`]. For example,

```rust
# use epserde::prelude::*;
# use core::slice::Iter;
let v = vec![0, 1, 2, 3];
// This is an iterator
let i: Iter<'_, i32> = v.iter();
// Serialize it by wrapping it in a SerIter
let file = std::env::temp_dir().join("iterator");
SerIter::<i32, _>::from(i).store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// We deserialize as a vector, even if we are getting back a reference
let t: &[i32] = <Vec<i32>>::deserialize_eps(b.as_ref())?;
let t: Vec<i32> = <Vec<i32>>::load_full(&file)?;
let t: MemCase<Vec<i32>> = <Vec<i32>>::load_mmap(&file, Flags::empty())?;

// Or as a boxed slice
let t: &[i32] = <Box<[i32]>>::deserialize_eps(b.as_ref())?;

// Within a structure
#[derive(Epserde, Debug, PartialEq, Eq, Default, Clone)]
struct Data<A> {
    s: A,
}

let d = Data { s: SerIter::<i32, _>::from(v.iter()) };
// Serialize it
d.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// We deserialize the field as a vector, even if we are getting back a reference
let t: Data<&[i32]> = <Data<Vec<i32>>>::deserialize_eps(b.as_ref())?;
let t: Data<Vec<i32>> = <Data<Vec<i32>>>::load_full(&file)?;
let t: MemCase<Data<Vec<i32>>> = <Data<Vec<i32>>>::load_mmap(&file, Flags::empty())?;

// Or as a boxed slice
let t: Data<&[i32]> = <Data<Box<[i32]>>>::deserialize_eps(b.as_ref())?;

# Ok::<(), Box<dyn std::error::Error>>(())
```

Serialization consumes the iterator, so a [`SerIter`] can be serialized only
once: a second serialization returns an error.

### Smart pointers

Smart pointers such as [`Box`], [`Rc`], and [`Arc`] are supported by
_erasure_—they are removed from the serialization type, and they can be
reinstated at deserialization if you require them; they cannot be elements of
sequences or arrays, as they do not implement [`CopyType`]. For example,

```rust
# use epserde::prelude::*;
# use std::rc::Rc;
# use std::sync::Arc;
let s = Rc::new(vec![0_usize, 1, 2, 3]);
// Serialize it: the serialized data is that of the vector
let file = std::env::temp_dir().join("smart_pointer");
s.store(&file)?;
// Load the serialized form in a buffer
let b = std::fs::read(&file)?;

// We can deserialize as a vector
let t: &[usize] = <Vec<usize>>::deserialize_eps(b.as_ref())?;

// Or reinstate a smart pointer, not necessarily the same one
let t: Arc<&[usize]> = <Arc<Vec<usize>>>::deserialize_eps(b.as_ref())?;
let t: Rc<Vec<usize>> = <Rc<Vec<usize>>>::load_full(&file)?;
assert_eq!(s, t);

# Ok::<(), Box<dyn std::error::Error>>(())
```

Please see the documentation of the [`wrapper`] module for more details.

### Pinning a field with `force_full_copy`

By default the derive substitutes every occurrence of a type parameter with its
deserialization type, and deserializes every field by ε-copy deserialization if
it contains some type or lifetime parameter. The field-level attribute
`#[epserde(force_full_copy)]` opts a specific field out of that default: the
field is full-copy deserialized.

```rust
# use epserde::prelude::*;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct Inner<T>(T);

#[derive(Epserde, Debug, PartialEq)]
struct Outer<T>(#[epserde(force_full_copy)] Inner<T>);

let s: Outer<Vec<isize>> = Outer(Inner(vec![0, 1, 2, 3]));
let file = std::env::temp_dir().join("force_full_copy");
s.store(&file)?;
let b = std::fs::read(&file)?;

// force_full_copy pins the inner field: its type stays Inner<Vec<isize>> in the
// deserialization type rather than being substituted to Inner<&[isize]>.
let t: Outer<Vec<isize>> =
    <Outer<Vec<isize>>>::deserialize_eps(b.as_ref())?;
assert_eq!(s.0.0, t.0.0);

# Ok::<(), Box<dyn std::error::Error>>(())
# }
```

`force_full_copy` takes no arguments and affects only deserialization. It is
rejected if it appears anywhere inside a type marked `#[epserde(zero_copy)]`, as
the marker has no meaning there, or on a field whose type contains no type or
lifetime parameter to be replaced, as the field is full-copy also without it.

Marking a field whose type contains a parameter that also appears in another
unmarked field is inconsistent, and it is a compile-time error, which suggests
three remedies: restricting the parameter with `T: for<'a> Deser<Type<'a> =
T>`, marking the other field, or listing the parameter in
`#[epserde(full_copy(T))]` and removing the field attribute from the fields that
become full-copy.

The type-level attribute `#[epserde(full_copy(T, U, …))]` declares that the
listed type parameters are full-copy. It is necessary when the type of a field
holds a parameter in a full-copy field of its own (e.g., a field marked
`force_full_copy`): the deserialization type of the field keeps the parameter,
and the derive must be told so (there is an example in the section on
[stability](#stability)). A field whose type parameters are all listed, and
whose type mentions no lifetime parameter, is full-copy. The attribute is
rejected on zero-copy types, on const parameters, and on identifiers that are
not declared type parameters.

If a parameter occurs only in [`PhantomData`] throughout the type, that is, also
inside the types of the fields, list it in the type-level attribute
`#[epserde(phantom(T, U, …))]` (see the [`PhantomData`](#phantomdata) section).

### Pinning associated types with `bound`

When a type parameter `B` has a trait bound with an associated type, and both
`B` and that associated type are used as a field type, the latter will be
replaced with the type associated to [`DeserType<'_, B>`], which might cause
problems as the compiler does not know how the new associated type is related to
the original one. You can sometimes solve this problem by adding trait bounds
using the `bound` attribute. In this case, we pin the associated type `Mask` of
the trait `HasMask` to be the same for both the original type `B` and its
deserialization type:

```rust
use epserde::prelude::*;

trait HasMask {
    type Mask: SerInner + DeserFullInner + DeserEpsInner + Copy + 'static;
}

# impl HasMask for Vec<usize> { type Mask = usize; }
# impl HasMask for Box<[usize]> { type Mask = usize; }
# impl HasMask for &[usize] { type Mask = usize; }
#[derive(Epserde, Debug, Clone)]
#[epserde(bound(
    deser = "for<'a> <B as Deser>::Type<'a>: HasMask<Mask = B::Mask>"
))]
struct Data<B: HasMask> {
    bits: B,
    mask: B::Mask,
}
```

Without the `bound` attribute, this would fail to compile because the
deserialization type `Data<DeserType<'a, B>>` expects a field of type
`<DeserType<'a, B> as HasMask>::Mask`, but the generated code produces a value
of type `<B as HasMask>::Mask`. The bound tells the compiler these are the same
type. The field `mask` is full-copy, as its type is a projection, so this
works for every type `Mask`.

### [`PhantomData`]

[`PhantomData`] undergoes a special treatment: its type parameter `T` does not
have to be (de)serializable or sized—it is sufficient that it implements
[`TypeHash`]. For this reason, we provide [`TypeHash`] implementations for
`*const T`, `&T`, `&mut T`, function pointers, `str`, and `[T]`. In particular,
`PhantomData<fn() -> T>` is the idiomatic marker for a type that does not own a
`T`: it is `Send` and `Sync` whatever `T` is, and `T` can be unsized.

When `T` appears both as a parameter of a [`PhantomData`] field and as the type
of another field, the `Epserde` derive substitutes `T` inside [`PhantomData<T>`]
natively, so the following code compiles and round-trips correctly:

```rust
# use epserde::prelude::*;
# use std::marker::PhantomData;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
#[derive(Epserde, Debug, PartialEq, Eq, Clone, Default)]
struct Data<T> {
    data: T,
    phantom: PhantomData<T>,
}

let s: Data<Vec<isize>> = Data { data: vec![0, 1, 2, 3], phantom: PhantomData };
let file = std::env::temp_dir().join("phantom_data");
s.store(&file)?;
let b = std::fs::read(&file)?;

// The data field is substituted to &[isize] in the ε-copy deserialized form,
// and so is the phantom slot.
let t = <Data<Vec<isize>>>::deserialize_eps(b.as_ref())?;
assert_eq!(s.data.as_slice(), t.data);
let _phantom_check: PhantomData<&[isize]> = t.phantom;
#     Ok(())
# }
```

Note how the phantom field originally of type `PhantomData<Vec<isize>>` becomes
`PhantomData<&[isize]>` in the ε-copy deserialized form, consistently with the
substitution applied to `data`.

This special treatment, however, works only when the derive can see the
[`PhantomData`] field. When a parameter is phantom throughout the type, but it
occurs as a bare generic argument of a field type, the derive's local, syntactic
analysis cannot know that the field type keeps it in a [`PhantomData`] slot. The
type-level attribute `#[epserde(phantom(T, U, …))]` declares that the listed
type parameters are phantom throughout the type: they are left completely
untouched, so they can be instantiated with types that are not serializable at
all, such as `str`:

```rust
# use epserde::prelude::*;
# use std::marker::PhantomData;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
#[derive(Epserde, Debug, PartialEq, Eq, Clone)]
struct Inner<K: ?Sized, T> {
    data: T,
    phantom: PhantomData<K>,
}

// K appears as a bare generic argument of the field type, but Inner keeps it
// in a PhantomData slot: we declare it phantom throughout the type.
#[derive(Epserde, Debug, PartialEq, Eq, Clone)]
#[epserde(phantom(K))]
struct Data<K: ?Sized, T> {
    inner: Inner<K, T>,
}

let s: Data<str, Vec<isize>> = Data {
    inner: Inner { data: vec![0, 1, 2, 3], phantom: PhantomData },
};
let file = std::env::temp_dir().join("phantom_param");
s.store(&file)?;
let b = std::fs::read(&file)?;

// K stays str in the ε-copy deserialized form; only T is substituted.
let t = <Data<str, Vec<isize>>>::deserialize_eps(b.as_ref())?;
assert_eq!(s.inner.data.as_slice(), t.inner.data);
#     Ok(())
# }
```

Like `full_copy(…)`, the attribute is rejected on zero-copy types, on const
parameters, and on identifiers that are not declared type parameters;
moreover, a parameter cannot be listed both in `phantom(…)` and in
`full_copy(…)`, as `phantom(…)` already keeps the parameter in the
deserialization type.

### `impl` blocks for nested types

When you write `impl` blocks that work both for the original type and for the
deserialization type, for type parameters that are replaced by a reference you
need to use a suitable trait bound, usually `AsRef<[T]>`. For example,

```rust
# use epserde::prelude::*;
// Intended usage: MyStruct<Vec<usize>> or MyStruct<Box<[usize]>>
#[derive(Epserde)]
struct MyStruct<A> {
    data: A,
}

/// This method can be called on both an original and an ε-copied structure
impl <A: AsRef<[usize]>> MyStruct<A> {
    fn sum(&self) -> usize {
        self.data.as_ref().iter().sum()
    }
}
```

However, if we nest generic types, the `impl` section needs to be written
by unrolling the nested type, as we need to bound the inner type parameters:

```rust
# use epserde::prelude::*;
# #[derive(Epserde)]
# struct MyStruct<A> {
#     data: A,
# }
# impl <A: AsRef<[usize]>> MyStruct<A> {
#     fn sum(&self) -> usize {
#         self.data.as_ref().iter().sum()
#     }
# }
#[derive(Epserde)]
struct MyNestedStruct<B> {
    inner: B,
}

/// Note how we had to unroll the nested type
impl <A: AsRef<[usize]>> MyNestedStruct<MyStruct<A>> {
    fn sum(&self) -> usize {
        self.inner.sum()
    }
}
```

### Several structures in the same file

You can serialize several structures one after the other, as the serialized form
of each structure is self-contained. If you want to ε-copy deserialize them in
place, however, the first byte of each structure must be [sufficiently aligned]:
before serializing a structure, you must pad the data to a multiple of the
constant [`EPS_ALIGN_OF`] of its type:

```rust
# use epserde::prelude::*;
use std::io::{BufReader, BufWriter, Seek, SeekFrom, Write};

let v: Vec<u8> = vec![0, 1, 2];
let w: Vec<u64> = vec![3, 4, 5];

let file = std::env::temp_dir().join("two_vectors");
let mut writer = BufWriter::new(std::fs::File::create(&file)?);

// Serialize the first vector, which starts at position zero
let len = v.serialize(&mut writer)?;
// Pad the file so that the second vector is aligned, and serialize it
let start = len.next_multiple_of(<Vec<u64> as DeserEpsInner>::EPS_ALIGN_OF);
writer.write_all(&vec![0; start - len])?;
w.serialize(&mut writer)?;
drop(writer);

// Load the file in memory aligned to 16 bytes
let b = <AlignedCursor>::from_slice(&std::fs::read(&file)?);
let b = b.as_bytes();

// Both vectors are deserialized as references inside b
let t: &[u8] = <Vec<u8>>::deserialize_eps(&b[..len])?;
let u: &[u64] = <Vec<u64>>::deserialize_eps(&b[start..])?;
assert_eq!(v, t);
assert_eq!(w, u);

// Full-copy deserialization leaves the reader at the end of the structure, so
// we just have to skip the padding
let mut reader = BufReader::new(std::fs::File::open(&file)?);
let t = <Vec<u8>>::deserialize_full(&mut reader)?;
reader.seek(SeekFrom::Start(start as u64))?;
let u = <Vec<u64>>::deserialize_full(&mut reader)?;
assert_eq!(v, t);
assert_eq!(w, u);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The start of the memory region containing the data must be sufficiently aligned
for all the structures, too: here we use an [`AlignedCursor`], whose memory is
aligned to 16 bytes by default. Note that ε-copy deserialization does not return
the number of bytes it has read, so you must know where each structure starts:
for example, you can store the starting positions separately.

If you use only full-copy deserialization, no padding is necessary. The same
happens if you load each structure with [`read_mem`], passing a reader
positioned at the start of the structure and the length returned by
[`serialize`], as the structure will be copied into its own,
sufficiently aligned memory.

### More examples

The [`examples` directory] contains many worked-out examples, which also print
the [schema] of the serialized data, and thus require the feature `schema`
(e.g., `cargo run --example array --features schema`). The [`sux-rs`] crate
contains several data structures that use ε-serde.

## Features

- `std` (default): support for the standard library; without it, the crate is
  `no_std` (but requires `alloc`), and the convenience methods based on files,
  such as [`DeserializeFull::load_full`], are not available.

- `mmap` (default): support for memory-mapped files based on [mmap_rs]
  (implies `std`).

- `derive` (default): the procedural macros [`Epserde`] and [`TypeInfo`].

- `mem_dbg`: implementations of [`MemDbg`] and [`MemSize`] for the ε-serde
  structures containing data, such as [`MemCase`] and [`AlignedCursor`].

- `schema`: the method [`Serialize::serialize_with_schema`], which also returns
  a [schema] describing the serialized data. It is mainly useful for debugging
  and to check cross-language interoperability.

## Design

Every type (de)serializable with ε-serde has three features that are in
principle orthogonal, but that in practice often condition one another:

- the type has a _serialization type_, which is the type we write when
  serializing;
- the type has a _deserialization type_, which is the type you
  obtain after an ε-copy deserialization invoked on the type (a type supporting
  full-copy deserialization only has none);
- the type can be either deep-copy, or zero-copy, or without a copy type.

The (de)serialization types of a hand-written implementation are almost
arbitrary: the deserialization type must be covariant in its lifetime, and the
serialization type must implement [`TypeHash`] and [`AlignHash`] (for a
zero-copy type, it is the type itself). In general, however, one tries to have a
deserialization type that is somewhat compatible with the original type, in the
sense that they both satisfy a trait for which implementations can be written:
for example, ε-copy deserialization turns vectors/boxed slices of zero-copy
types into references to slices, so implementations can be written for
`AsRef<[·]>` and will work both on the original and the deserialized instance.
The serialization type is obtained after some normalization and erasure:
references to slices and iterators are serialized for convenience as boxed
slices, and smart pointers such as [`Rc`] are erased.

Being zero-copy or deep-copy decides how the type will be treated upon
deserialization. Instances of zero-copy types are ε-copy deserialized as a
reference, whereas instances of deep-copy types are always recursively
deserialized in allocated memory.

Sequences (vectors and boxed slices) of zero-copy types are ε-copy deserialized
using a reference to a slice, whereas sequences of deep-copy types are
deserialized in allocated memory (to sequences of the deserialization types). It
is important to remark that you cannot serialize a sequence or an array whose
elements are of a type that implements neither [`ZeroCopy`] nor [`DeepCopy`],
such as a smart pointer (see the following section and the [`CopyType`]
documentation for a deeper explanation).

Logically, zero-copy types should be deserialized to references, and this indeed
happens in most cases, and certainly in the derived code: however, _primitive
types are always deserialized by value_, that is, their deserialization type is
the type itself. There are three reasons behind this non-orthogonal choice:

- primitive types occupy so little space that deserializing them as a reference
  is not efficient;
- if a type parameter `T` is a primitive type, writing generic code for
  `AsRef<T>` is really not nice;
- deserializing primitive types to a reference would require further padding to
  align them.

The same happens for nonzero integers and for the zero-sized types of the
standard library (e.g., `()` and [`PhantomData`]): we say that all these types
are _ε-copy deserialized by value_. As no other type is, when deserializing a
1-tuple containing a primitive type one obtains a reference (and indeed this
workaround can be used if you really need to deserialize a primitive type as a
reference). A zero-copy structure containing a single field of primitive type is
deserialized as a reference, too.

Instances of deep-copy types instead are serialized and deserialized
recursively, field by field. The basic idea in ε-serde is that during ε-copy
deserialization a type is replaced with its deserialization type. Since the
deserialization type is defined recursively, replacement can happen at any depth
level.

Replacement happens in the fields whose type contains a type or lifetime
parameter (the [specification](#ε-copy--full-copy-fields-and-parameters) has the
precise rules), and it can be [turned
off](#pinning-a-field-with-force_full_copy) for a specific field.

This approach makes it possible to write ε-serde-aware structures that hide from
the user the substitution. A good example is the [`BitFieldVec`] structure from
[`sux`], which exposes an array of fields of fixed bit width using (usually) a
`Vec<usize>` as a backend; except for extension methods, all methods of
[`BitFieldVec`] come from the trait [`BitFieldSlice`]. If you have your own
user-defined type and one of the fields is of type `A`, when serializing an
instance with `A` equal to `BitFieldVec<Vec<usize>>`, upon ε-copy
deserialization you will get a version of your instance with that field of type
`BitFieldVec<&[usize]>`. All this will happen under the hood because
[`BitFieldVec`] is ε-serde-aware, and in fact you will not even notice the
difference if you access both versions using the trait [`BitFieldSlice`].

## Specification

In this section we describe in a somewhat formal way the specification of
ε-serde. We suggest getting acquainted with the examples before reading it.

### The main traits

The main traits of ε-serde are [`SerInner`], which specifies how to serialize a
type, and [`DeserFullInner`] and [`DeserEpsInner`], which specify how to
deserialize it in each of the two ways; a type can implement just one of the
latter two. [`SerInner`] has an associated [`SerType`], which is
(approximately) the type that will be actually serialized; this approach makes
it possible, for example, to serialize iterators as boxed slices.
[`DeserEpsInner`] has, through its supertrait [`Deser`], an associated
_deserialization type_ [`Deser::Type<'_>`], which has a lifetime and will be
used to deserialize instances from in-memory data, mostly referencing such data
instead of copying it: we call this process _ε-copy deserialization_.

The approximation above is due to the fact that when user-defined types are
involved the serialization type might not be expressible in source code: for
example, the type `S` declared as `struct S(Rc<Vec<usize>>)`, which has no type
parameters, has [`SerType`] equal to `Self`, but its serialization type is
actually `S(Box<[usize]>)` as the [`Rc`] is erased and the [`Vec`] is
normalized to a boxed slice. The property we maintain is that the
[`TypeHash`] is computed on the actual serialization type, so user-defined types
with the same serialization type can be deserialized interchangeably.

The traits concerning serialization are in the module [`ser`], those concerning
deserialization in the module [`deser`], and those describing types (copy
types, hashes) in the module [`traits`]. Sequences and arrays select the code
for zero-copy or deep-copy elements through the helper traits [`SerHelper`],
[`DeserHelper`], [`DeserFullHelper`], and [`DeserEpsHelper`], which generic code
serializing or deserializing sequences of a type parameter `T` needs in its
bounds (e.g., `[T]: SerHelper<<T as CopyType>::Copy>`).

### Types

Within ε-serde, types are classified as [_deep-copy_] or [_zero-copy_] by
implementing the [`CopyType`] trait with associated type [`CopyType::Copy`]
equal to [`Deep`] or [`Zero`]; types without such an implementation, such as
smart pointers, have no copy type.

Deep-copy types are types that must be serialized and deserialized field by
field.

Zero-copy types instead have the property that their memory representation can
be serialized as a sequence of bytes, once padding bytes have been replaced with
zeros; a reference to the sequence is then a valid reference to an instance of
the type. This happens because `repr(C)` guarantees a fixed memory layout, and
because the type does not contain any reference to other data.

There is a blanket implementation for the [`DeepCopy`] trait for all types
implementing [`CopyType`] with associated type [`CopyType::Copy`] equal to
[`Deep`] and also implementing [`SerInner`] with [`SerInner::SerType`]
implementing [`TypeHash`] and [`AlignHash`].

Zero-copy types implement the unsafe [`ZeroCopy`] trait, which requires
[`CopyType`] with associated type [`CopyType::Copy`] equal to [`Zero`], and
[`Copy`], [`TypeHash`], [`AlignHash`], [`PadTo`], [`DeserFullInner`],
[`DeserEpsInner`], and [`SerInner`] with [`SerType`] equal to `Self`; they must
also outlive the `'static` lifetime, and be `repr(C)`. Note that in this case we
bound the original type, rather than the [`SerType`], because zero-copy types
are always serialized as themselves, and all fields of a zero-copy type are
zero-copy as well. The trait specifies which bit patterns are valid values of
the type, and where its padding bytes are.

Zero-copy types cannot contain any reference, but this condition cannot be
checked by the compiler (`'static` does not prevent, say, references to string
constants), which is one of the reasons why [`ZeroCopy`] is unsafe (the other is
that unsafe code relies on the correctness of its items).

Note that the elements of sequences (vectors, boxed slices, and slices), of
arrays, and of iterators must implement [`CopyType`], whereas the fields of a
deep-copy type can be of a type without such an implementation, such as
`Rc<Vec<usize>>`.

### ε-copy / full-copy fields and parameters

Given a type `S` with generics, a field is _full-copy_ if it mentions no
lifetime parameter and does not contain type parameters outside those listed in
the type-level attribute `#[epserde(full_copy(T, U, …))]`, or it is marked with
`#[epserde(force_full_copy)]`. A field is _ε-copy_ otherwise. A type parameter
`T` is _full-copy_ if it is listed in `#[epserde(full_copy(T, U, …))]` or it
appears in a full-copy field, and is _ε-copy_ if it appears in an ε-copy field
and is not listed. Occurrences in a [`PhantomData`], in a projection such as
`T::Assoc`, or listed in the type-level attribute `#[epserde(phantom(T, U, …))]`
are not accounted for. A type parameter can be both ε-copy and full-copy only if
its deserialization type is the parameter itself (e.g., it has the bound `T:
for<'a> Deser<Type<'a> = T>`), and a special diagnostic is emitted otherwise.
Analogously, a lifetime parameter is _ε-copy_ if it appears in an ε-copy field,
and then it cannot appear in a full-copy field.

Note that listing a parameter in `#[epserde(full_copy(T, U, …))]` is a
declaration: an ε-copy field can contain a listed parameter if its type
deserializes that parameter full-copy, but if its type deserializes that
parameter ε-copy the code does not compile.

The fundamental idea at the basis of ε-serde is that ε-copy parameters make it
possible to deserialize a value so that it refers to serialized zero-copy data
without copying it. For example, given a structure

```rust
struct Good<A> {
    data: A,
}
```

if `A` is `Vec<Z>` and `Z` is zero-copy, then we can deserialize an instance of
`Good<Vec<Z>>` from in-memory data by replacing `Vec<Z>` with `&[Z]`, and the
resulting structure will have deserialization type `Good<&[Z]>`: the slice will
refer directly to the serialized data, and only a small fraction of the
structure (a pointer and an integer) will need to be allocated—hence, the term
“ε-copy”.

This replacement happens recursively thanks to Rust's type system. As long as
`impl` sections are written in terms of traits implemented by both the original
type and its deserialization type, the code will work
transparently on both types; in this case, methods should be written with the
bound `A: AsRef<[Z]>`.

### Serialization and deserialization types

In general the serialization type of a type is the type itself, but there is
some normalization and erasure involved (e.g., vectors and references to slices
become boxed slices, strings become `Box<str>`, and references and smart
pointers such as [`Rc`] are erased).
Moreover, a few types that are not really serializable have a convenience
serialization type (e.g., iterators become boxed slices through the wrapper
[`SerIter`]).

The deserialization type, instead, is the main technical novelty of ε-serde: it
is a reference, instead of an instance, for zero-copy types (except for the
types ε-copy deserialized by value, such as primitive types), and a reference to
a slice, rather than owned data, for vectors and boxed slices of zero-copy types
(arrays of zero-copy types are zero-copy). For vectors, boxed slices, and arrays
of deep-copy types it is obtained by replacing their type parameter with its
deserialization type. For types deriving [`Epserde`], it is obtained by
replacing ε-copy parameters with their deserialization type.

Note that the deserialization type is an _actual associated type_,
[`Deser::Type`], contrary to the serialization type, of which [`SerType`] is
only an approximation.

For example:

- `DeserType<'_, T>` is `&T` if `T` is zero-copy, unless `T` is ε-copy
  deserialized by value (e.g., a primitive type), in which case it is `T`;

- `DeserType<'_, Vec<T>>` is `&[T]` if `T` is zero-copy, but
  `Vec<DeserType<'_, T>>` if `T` is deep-copy: for example,
  `DeserType<'_, Vec<u64>>` is `&[u64]`, and `DeserType<'_, Vec<String>>` is
  `Vec<&str>`;

- `DeserType<'_, Good<T>>` is `Good<DeserType<'_, T>>`: for example,
  `DeserType<'_, Good<u64>>` is `Good<u64>`, and `DeserType<'_, Good<String>>`
  is `Good<&str>`;

- `DeserType<'_, Good<Vec<T>>>` is `Good<&[T]>` if `T` is zero-copy, but
  `Good<Vec<DeserType<'_, T>>>` if `T` is deep-copy;

- `DeserType<'_, Good<Vec<Vec<T>>>>` is `Good<Vec<&[T]>>` if `T` is zero-copy,
  but `Good<Vec<Vec<DeserType<'_, T>>>>` if `T` is deep-copy.

More precisely, given a user-defined type `T`:

- if `T` is zero-copy, the serialization type is `T`, and the deserialization
  type is `&T`;

- if `T` is a deep-copy concrete type obtained by resolving the type parameters
  `P₀`, `P₁`, `P₂`, … of a type definition (struct or enum) to concrete types
  `T₀`, `T₁`, `T₂`, …, then the serialization type is obtained by resolving each
  parameter `Pᵢ` with the serialization type of `Tᵢ` (the derive code
  substitutes `Pᵢ` with `<Pᵢ as SerInner>::SerType` in the [`SerType`]); the
  deserialization type is obtained instead by resolving each ε-copy type
  parameter `Pᵢ` with the deserialization type of `Tᵢ` (the derive code
  substitutes `Pᵢ` with `<Pᵢ as Deser>::Type<'_>` in [`Deser::Type`]), whereas
  full-copy parameters are kept unchanged. (Note that the first rule still
  applies, so if `Tᵢ` is zero-copy, but not ε-copy deserialized by value, its
  deserialization type is `&Tᵢ`.) Lifetime parameters are the same in the
  serialization type, whereas in the deserialization type the ε-copy ones are
  replaced with its lifetime. See [ε-copy and full-copy
  parameters](#ε-copy--full-copy-fields-and-parameters) for the definition of
  ε-copy parameters.

For standard types, we have:

- all primitive types, such as `u8`, `i32`, `f64`, `char`, `bool`, etc., the
  nonzero integer types, such as `NonZeroU32`, and zero-sized types such as
  `()`, `RangeFull`, `PhantomData<T>`, etc., are zero-copy and their
  (de)serialization type is themselves; note however that when `T` is an ε-copy
  type parameter, the `Epserde` derive substitutes `T` inside `PhantomData<T>`,
  so the ε-copy deserialized form carries `PhantomData<DeserType<'_, T>>`;

- `Option<T>` is deep-copy and its (de)serialization type is itself, with `T`
  replaced by its (de)serialization type;

- `Vec<T>`, `Box<[T]>`, and `&[T]` are deep-copy, whereas `SerIter<T>` has no
  copy type; their serialization type is `Box<[T::SerType]>`; the
  deserialization type of `Vec<T>`/`Box<[T]>` is `&[T]` if `T` is zero-copy, and
  `Vec<DeserType<'_, T>>`/`Box<[DeserType<'_, T>]>` if `T` is deep-copy; `&[T]`
  supports ε-copy deserialization only, and only if `T` is zero-copy, with
  deserialization type `&[T]`; `SerIter<T>` is not deserializable;

- arrays `[T; N]` are zero-copy if and only if `T` is zero-copy: their
  serialization type is `[T::SerType; N]`, and their deserialization type is
  `&[T; N]` if `T` is zero-copy, but `[DeserType<'_, T>; N]` if `T` is
  deep-copy;

- tuples up to size 12 made of the same zero-copy type `T` are zero-copy, their
  serialization type is themselves, and their deserialization type is a
  reference to themselves (the other cases must be covered using [newtypes]);

- [`String`], `Box<str>` and `&str` are deep-copy, and their serialization type
  is `Box<str>`; their deserialization type is `&str`, and `&str` supports
  ε-copy deserialization only;

- `Bound<T>`, `ControlFlow<B, C>`, `Result<T, E>`, and ranges other than
  `RangeFull` behave like user-defined deep-copy types;

- `BuildHasherDefault<H>` is deep-copy and its (de)serialization type is itself;

- `Box<T>`, `Rc<T>`, and `Arc<T>`, for sized `T`, have no copy type; their
  serialization type is that of `T` (they are erased), whereas their
  deserialization type is `Box<DeserType<'_, T>>`, `Rc<DeserType<'_, T>>`, and
  `Arc<DeserType<'_, T>>`, respectively: for example, the deserialization type
  of `Arc<Vec<u64>>` is `Arc<&[u64]>`;

- `&T` and `&mut T`, for sized `T`, have no copy type, and their serialization
  type is that of `T`; `&T` supports ε-copy deserialization only, and only if
  `T` is zero-copy and its deserialization type is `&T`, which is then the
  deserialization type of `&T`, too; `&mut T` is not deserializable.

### Stability

For the replacement of parameters to work, a type `S` with generics must be
_locally ε-copy stable_: for every choice of its type parameters, the type
obtained by replacing the ε-copy type parameters with their deserialization
types must be the type of the value built by ε-copy deserialization, which
ε-copy deserializes the ε-copy fields and full-copy deserializes the full-copy
fields, as described in the [next section](#serialization-and-deserialization).

When this does not happen, the derive emits (when possible) code that fails
to type-check where the type is defined, or the compiler detects type
inconsistencies. The user can restore stability by adding
`#[epserde(force_full_copy)]` to a suitable field, a bound `T: DeepCopy` on a
parameter, or by adding a parameter to the `#[epserde(full_copy(T, U, …))]`
list. Note that by making all fields full-copy one can always obtain stability,
provided that their types support full-copy deserialization, but losing the
usefulness of ε-copy deserialization.

The first and foremost cause of instability is a sequence or an array whose
element type is a type parameter, in an ε-copy field:

```ignore
# use epserde::prelude::*;
#[derive(Epserde)]
struct Unstable<X>(Vec<X>);
```

In this case the compiler will emit a very specific error, explaining that `X`
must be deep-copy, and that, alternatively, the error can also be solved with
the type attribute `#[epserde(full_copy(X))]`, or with the field attribute
`#[epserde(force_full_copy)]` on `Vec<X>`. The problem here is that since the
field is ε-copy, the deserialization type of `Vec<Z>` is `&[Z]` if `Z` is
zero-copy, but no choice of the type parameter of `Unstable` gives a field of
type `&[Z]`; as a consequence, the result of the recursive ε-copy
deserialization is `&[Z]`, but the derive-generated code tries to assign it to a
field of type `Vec<DeserType<'_, X>>`.

It is also worth noting that in ε-copy deserialization, once the recursion
traverses a full-copy field the rest of the deserialization process for that
field is full-copy, and no more ε-copy deserialization happens for the fields
nested inside it, even if they are ε-copy. This is the other reason for
instability.

For example:

```ignore
# use epserde::prelude::*;
#[derive(Epserde)]
struct Full<X>(#[epserde(force_full_copy)] X);
#[derive(Epserde)]
struct Eps<X>(Full<X>);
```

In this case, `X` is ε-copy in `Eps`, so the deserialization type of `Eps<X>` is
`Eps<DeserType<'_, X>>`, whose field has type `Full<DeserType<'_, X>>`. However,
`X` is full-copy in `Full`, so ε-copy deserialization of the field returns a
`Full<X>`, and the compiler reports the mismatch. The remedy is to declare that
`X` is full-copy in `Eps`, too, with the type attribute
`#[epserde(full_copy(X))]`.

### Serialization and deserialization

An ε-serde serialization process involves two types:

- `S`, the _serializing type_, which is the type of the instance you want to
  serialize. It must implement [`SerInner`] with associated type
  [`SerInner::SerType`] implementing [`TypeHash`] and [`AlignHash`] (which
  implies [`Serialize`] on `S` by a blanket implementation).

- Its _serialization type_, which, as mentioned, is approximately [`<S as
  SerInner>::SerType`].

When you invoke serialize on an instance of type `S`, ε-serde writes a header
containing a magic cookie ([`MAGIC`]), which is also an endianness marker, the
major and minor version of the format ([`VERSION`]), the size of `usize`, a
[type hash] which is derived from [`S::SerType`], and which represents the
definition of the serialization type (copy type, field names, types, etc.), an
[alignment hash] which is derived from the alignment of [`S::SerType`]
(essentially, recording where padding had been inserted in the zero-copy parts
of the type), the name of [`S::SerType`] for debugging, and then recursively the
data contained in the instance.

The type hash of a type deriving [`Epserde`] depends also on the path of the
module containing the type and on its name: moving the type to another module,
renaming the type, or renaming the crate containing it makes the data
serialized before unreadable.

The name of the type is that returned by [`core::any::type_name`], which might
change with the version of the compiler: thus, serializing the same value
yields the same bytes only with the same version of the compiler.
Deserialization does not use the name, so it reads data serialized with any
version of the compiler.

Serialization never writes the padding bytes of zero-copy types, as they are
uninitialized: if [`ZeroCopy::NO_PADDING_BYTES`] is false, values are copied to
a buffer, where padding bytes are replaced with zeros by
[`ZeroCopy::clear_padding_bytes`]. For a zero-copy enum with fields, the bytes
between the tag and the fields, and those following the fields of a variant that
is shorter than the enum, are padding, too.

Note that the [type hash] depends on the serialization type only, which, as
discussed in the section on [the main traits](#the-main-traits), might not be
expressible in source code.

An ε-serde deserialization process involves instead three types:

- `D`, the _deserializing type_, which must implement [`DeserFullInner`] or
  [`DeserEpsInner`], depending on the kind of deserialization, and again
  [`SerInner`] with associated type [`SerInner::SerType`] implementing
  [`TypeHash`] and [`AlignHash`], so the blanket implementation for
  [`DeserializeFull`] or [`DeserializeEps`] applies. This is the type on which
  deserialization methods are invoked.

- The _serialization type_, which is approximately [`D::SerType`].

- The associated _deserialization type_ [`DeserType<'_, D>`].

In general `D` is the same as `S`, but the only relevant condition for using a
deserializing type `D` on a stored value serialized with serializing type `S` is
that they have the same serialization type, that is, the [type hash] of
[`D::SerType`] is equal to that of [`S::SerType`]. Thus, the normalization and
erasure rules give some latitude in the choice of the deserializing type: for
example, if you serialized a `Vec<T>`, you can full-copy deserialize it as a
`Box<[T]>`, or an `Rc<Box<[T]>>`, or ε-copy deserialize it as an `Arc<Vec<T>>`,
obtaining an `Arc<&[T]>` if `T` is zero-copy.

There are two kinds of deserialization, to which two different _deserialized
types_ correspond:

- _Full-copy deserialization_, performed by [`deserialize_full`],
  recursively full-copy deserializes the serialized data from a [`Read`] and
  builds an instance of `D`. This is basically a standard deserialization,
  except that it is usually much faster if you have large sequences of zero-copy
  types, as they are deserialized in a single [`read_exact`], or in large
  chunks.

- _ε-copy deserialization_, performed by [`deserialize_eps`], accesses
  the serialized data as a byte slice, and builds an instance of
  `DeserType<'_, D>` that refers to the data inside the byte slice. In this
  case, if the deserializing type is zero-copy, the result is just a reference
  to the data; if it is a sequence of zero-copy types (e.g., a vector), the
  result is a reference to a slice; if it is a deep-copy type, the ε-copy fields
  are recursively ε-copy deserialized, and the full-copy fields are full-copy
  deserialized.

For the standard types and for types deriving [`Epserde`], deserialization never
changes the serialization type: the serialization type of `DeserType<'_, D>` is
the same as that of `D`, as the references, slices, and string slices introduced
by ε-copy deserialization have the same serialization type as the types they
replace. Thus, a value deserialized from the output of a serialization,
full-copy or ε-copy, can be serialized again with the same version of the
compiler, yielding the same bytes, as padding bytes are always written as zeros.

Whichever method you invoke on `D`, deserialization will happen only if the type
hash of [`D::SerType`] matches that of [`S::SerType`], and the same must happen
for the alignment hash: otherwise, you will get an error. Note that the
serialized data does not contain a structural copy of any type: it is the
responsibility of the code invoking the deserialization method to know the type
of the data it is reading.

### Checked deserialization

In checked mode, zero-copy values are validated by [`ZeroCopy::is_valid_bits`],
unless [`ZeroCopy::ANY_BITS`] is true, which means that the type accepts every
bit pattern (this is the property expressed by [`AnyBitPattern`] in
[`bytemuck`]):

- primitive numeric types, `()`, `RangeFull`, `PhantomData<T>`, and arrays and
  tuples of such types, accept every bit pattern;

- `bool`, `char`, and nonzero integers have invalid bit patterns, and are
  validated in constant time;

- a user-defined zero-copy structure accepts every bit pattern if the types of
  its fields do; otherwise, its fields are validated;

- the tag of a user-defined zero-copy enum is validated, and then the fields of
  the corresponding variant.

Thus, the elements of `Vec<T>`, `Box<[T]>`, and `&[T]`, if `T` is a
zero-copy type with invalid bit patterns, are validated in time linear in their
length, both by full-copy and ε-copy deserialization. Strings ([`String`],
`Box<str>`, and `&str`) are checked to be valid UTF-8, also in linear time.
Deep-copy types, as usual, are deserialized field by field, and the tags of
their enums are checked.

Checked deserialization never passes uninitialized memory to [`read_exact`], and
it does not inspect padding bytes, which accept every value. The type and
alignment hashes are checked as usual, but the soundness of checked
deserialization does not depend on them. All checked methods are safe, except
for [`DeserializeEps::mmap`], whose only safety requirement is that the
file is not modified while it is mapped.

The constants [`SerInner::NO_PADDING`], [`SerInner::NO_BIT_SCAN`], and
[`SerInner::NO_UTF8_SCAN`] state the properties asserted by the attributes and
macros described in a [previous
example](#asserting-properties-of-types). The [assertions section] of
the documentation of the [`checked`] module explains when the assertions are
evaluated.

## Derived and hand-made implementations

We strongly suggest using the procedural macro [`Epserde`] to make your own
types serializable and deserializable. Just invoking the macro on your structure
will make it fully functional with ε-serde. The behavior of the macro can be
controlled by a [number of attributes][list of all attributes]. The attribute
`#[epserde(zero_copy)]` can be used to make a structure zero-copy, albeit it
must satisfy [a few prerequisites].

The bounds of a derived type, written in the list of its parameters or in a
where clause, must hold for its (de)serialization types, too, as they are
instances of the same type with other type arguments: the generated
implementations [require it][bounds of a derived type].

The macro also provides an `#[epserde(bound(ser = ..., deser = ...))]`
attribute, which can be used to add trait bounds to the generated code of a
deep-copy type (see the [example above](#pinning-associated-types-with-bound) on
pinning associated types).

The type-level attributes `#[epserde(deser(full))]` and `#[epserde(deser(eps))]`
select the [kinds of deserialization] that the macro implements (by default,
both). With `deser(full)` the type supports full-copy deserialization only, and
it has no deserialization type, so the rules of ε-copy deserialization do not
apply to it (e.g., the type parameter of a field of type `Vec<A>` can be
zero-copy); with `deser(eps)` it supports ε-copy deserialization only, so a
type meant to be mapped into memory cannot be loaded by copy by mistake.

You can also implement by hand the traits [`CopyType`], [`PadTo`],
[`TypeHash`], [`AlignHash`], [`SerInner`], [`Deser`], [`DeserFullInner`],
and [`DeserEpsInner`] (plus the unsafe trait [`ZeroCopy`] for zero-copy types),
but the process is error-prone, and you must be fully aware of ε-serde's
conventions. The procedural macro [`TypeInfo`] can be used to generate
[`TypeHash`] and [`AlignHash`] automatically (plus [`PadTo`] for
zero-copy types).

A hand-made implementation of [`SerInner`] defines the constants of the trait
with the macro [`chain_constants!`], given the types its code relies upon.

## Acknowledgments

This software has been partially supported by project SERICS (PE00000014) under
the NRRP MUR program funded by the EU - NGEU, and by project ANR COREGRAPHIE,
grant ANR-20-CE23-0002 of the French Agence Nationale de la Recherche.
Views and opinions expressed are however those of the authors only and do not
necessarily reflect those of the European Union or the Italian MUR. Neither the
European Union nor the Italian MUR can be held responsible for them.

[`MemCase`]: https://docs.rs/epserde/latest/epserde/deser/struct.MemCase.html
[`encase`]: https://docs.rs/epserde/latest/epserde/deser/struct.MemCase.html#method.encase
[`MemOwned`]: https://docs.rs/epserde/latest/epserde/deser/type.MemOwned.html
[`MAGIC`]: https://docs.rs/epserde/latest/epserde/constant.MAGIC.html
[`VERSION`]: https://docs.rs/epserde/latest/epserde/constant.VERSION.html
[`store`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store
[`Flags`]: https://docs.rs/epserde/latest/epserde/deser/struct.Flags.html
[`AlignedCursor`]: https://docs.rs/epserde/latest/epserde/utils/struct.AlignedCursor.html
[`check_covariance!`]: https://docs.rs/epserde/latest/epserde/macro.check_covariance.html
[list of all attributes]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
[bounds of a derived type]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#bounds
[`examples` directory]: https://github.com/vigna/epserde-rs/tree/main/epserde/examples
[`uncase`]: https://docs.rs/epserde/latest/epserde/deser/struct.MemCase.html#method.uncase
[`ZeroCopy`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html
[`DeepCopy`]: https://docs.rs/epserde/latest/epserde/traits/trait.DeepCopy.html
[`CopyType`]: https://docs.rs/epserde/latest/epserde/traits/trait.CopyType.html
[`PadTo`]: https://docs.rs/epserde/latest/epserde/traits/trait.PadTo.html
[alignment hash]: https://docs.rs/epserde/latest/epserde/traits/trait.AlignHash.html
[`TypeHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.TypeHash.html
[`AlignHash`]: https://docs.rs/epserde/latest/epserde/traits/trait.AlignHash.html
[type hash]: https://docs.rs/epserde/latest/epserde/traits/trait.TypeHash.html
[`DeserFullInner`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserFullInner.html
[`DeserEpsInner`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserEpsInner.html
[`DeserializeFull`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html
[`DeserializeEps`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html
[`Deser`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html
[`Deserialize`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html
[`SerInner`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html
[`ser`]: https://docs.rs/epserde/latest/epserde/ser/index.html
[`deser`]: https://docs.rs/epserde/latest/epserde/deser/index.html
[`traits`]: https://docs.rs/epserde/latest/epserde/traits/index.html
[`SerHelper`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerHelper.html
[`DeserHelper`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserHelper.html
[`DeserFullHelper`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserFullHelper.html
[`DeserEpsHelper`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserEpsHelper.html
[`Serialize`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html
[`anyhow::Result`]: https://docs.rs/anyhow/latest/anyhow/type.Result.html
[backtraces are enabled]: https://doc.rust-lang.org/std/backtrace/index.html#environment-variables
[`downcast_ref`]: https://docs.rs/anyhow/latest/anyhow/struct.Error.html#method.downcast_ref
[`TypeInfo`]: https://docs.rs/epserde/latest/epserde/derive.TypeInfo.html
[`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
[`core::any::type_name`]: https://doc.rust-lang.org/core/any/fn.type_name.html
[`DeserializeFull::load_full`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html#method.load_full
[`DeserType`]: https://docs.rs/epserde/latest/epserde/deser/type.DeserType.html
[`DeserializeEps::load_mem`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mem
[`DeserializeEps::load_mmap`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mmap
[`DeserializeEps::read_mem`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.read_mem
[`DeserializeEps::read_mmap`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.read_mmap
[a few prerequisites]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html
[kinds of deserialization]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-deser-type-level-attribute
[deserialization type]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html#associatedtype.Type
[`Deser::Type<'_>`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html#associatedtype.Type
[`Deser::Type`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html#associatedtype.Type
[`DeserType<'_,T>`]: https://docs.rs/epserde/latest/epserde/deser/type.DeserType.html
[`DeserType<'_, B>`]: https://docs.rs/epserde/latest/epserde/deser/type.DeserType.html
[`sux`]: https://crates.io/crates/sux
[serde]: https://serde.rs/
[Abomonation]: https://crates.io/crates/abomonation
[rkyv]: https://crates.io/crates/rkyv/
[zerovec]: https://crates.io/crates/zerovec
[mmap_rs]: https://crates.io/crates/mmap-rs
[schema]: https://docs.rs/epserde/latest/epserde/ser/struct.Schema.html
[`Serialize::serialize_with_schema`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema
[`MemDbg`]: https://docs.rs/mem_dbg/latest/mem_dbg/trait.MemDbg.html
[`MemSize`]: https://docs.rs/mem_dbg/latest/mem_dbg/trait.MemSize.html
[`PhantomData`]: https://doc.rust-lang.org/std/marker/struct.PhantomData.html
[`PhantomData<T>`]: https://doc.rust-lang.org/core/marker/struct.PhantomData.html
[`Vec`]: https://doc.rust-lang.org/std/vec/struct.Vec.html
[`Iterator`]: https://doc.rust-lang.org/std/iter/trait.Iterator.html
[`SerIter`]: https://docs.rs/epserde/latest/epserde/impls/iter/struct.SerIter.html
[`Box`]: https://doc.rust-lang.org/std/boxed/struct.Box.html
[`Rc`]: https://doc.rust-lang.org/std/rc/struct.Rc.html
[`Arc`]: https://doc.rust-lang.org/std/sync/struct.Arc.html
[`wrapper`]: https://docs.rs/epserde/latest/epserde/impls/wrapper/index.html
[`BitFieldVec`]: https://docs.rs/sux/latest/sux/bits/bit_field_vec/struct.BitFieldVec.html
[`BitFieldSlice`]: https://docs.rs/sux/latest/sux/traits/bit_field_slice/trait.BitFieldSlice.html
[`S::SerType`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedtype.SerType
[`D::SerType`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedtype.SerType
[`SerType`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedtype.SerType
[`DeserType<'_, D>`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deser.html#associatedtype.Type
[`Read`]: https://doc.rust-lang.org/std/io/trait.Read.html
[`read_exact`]: https://doc.rust-lang.org/std/io/trait.Read.html#method.read_exact
[_deep-copy_]: https://docs.rs/epserde/latest/epserde/traits/trait.DeepCopy.html
[_zero-copy_]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html
[`Deep`]: https://docs.rs/epserde/latest/epserde/traits/struct.Deep.html
[`Zero`]: https://docs.rs/epserde/latest/epserde/traits/struct.Zero.html
[newtypes]: https://docs.rs/epserde/latest/epserde/impls/tuple/index.html
[`Copy`]: https://doc.rust-lang.org/std/marker/trait.Copy.html
[`SerInner::SerType`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedtype.SerType
[`<S as SerInner>::SerType`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedtype.SerType
[`sux-rs`]: https://crates.io/crates/sux
[`CopyType::Copy`]: https://docs.rs/epserde/latest/epserde/traits/trait.CopyType.html#associatedtype.Copy
[`String`]: https://doc.rust-lang.org/std/string/struct.String.html
[this example]: #structures-containing-references
[`SerInner::NO_PADDING`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedconstant.NO_PADDING
[`SerInner::NO_BIT_SCAN`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedconstant.NO_BIT_SCAN
[`SerInner::NO_UTF8_SCAN`]: https://docs.rs/epserde/latest/epserde/ser/trait.SerInner.html#associatedconstant.NO_UTF8_SCAN
[`ZeroCopy::is_valid_bits`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html#tymethod.is_valid_bits
[`ZeroCopy::ANY_BITS`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html#associatedconstant.ANY_BITS
[`ZeroCopy::NO_PADDING_BYTES`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html#associatedconstant.NO_PADDING_BYTES
[`ZeroCopy::clear_padding_bytes`]: https://docs.rs/epserde/latest/epserde/traits/trait.ZeroCopy.html#tymethod.clear_padding_bytes
[`AnyBitPattern`]: https://docs.rs/bytemuck/latest/bytemuck/trait.AnyBitPattern.html
[`bytemuck`]: https://docs.rs/bytemuck/latest/bytemuck/
[`DeserializeEps::mmap`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.mmap
[`chain_constants!`]: https://docs.rs/epserde/latest/epserde/macro.chain_constants.html
[`assert_no_padding!`]: https://docs.rs/epserde/latest/epserde/macro.assert_no_padding.html
[`assert_no_bit_scan!`]: https://docs.rs/epserde/latest/epserde/macro.assert_no_bit_scan.html
[assertions section]: https://docs.rs/epserde/latest/epserde/checked/index.html#assertions
[padding]: https://docs.rs/epserde/latest/epserde/checked/index.html#structures-with-padding
[`assert_no_utf8_scan!`]: https://docs.rs/epserde/latest/epserde/macro.assert_no_utf8_scan.html
[`checked`]: https://docs.rs/epserde/latest/epserde/checked/index.html
[`deserialize_full`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html#method.deserialize_full
[`load_full`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html#method.load_full
[`load_mem`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mem
[`load_mmap`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.load_mmap
[`EPS_ALIGN_OF`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserEpsInner.html#associatedconstant.EPS_ALIGN_OF
[sufficiently aligned]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#alignment
[`read_mem`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.read_mem
[`read_full`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeFull.html#method.read_full
[`serialize`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize
[`deserialize_eps`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.deserialize_eps
[`deserialize_eps_unchecked`]: https://docs.rs/epserde/latest/epserde/deser/trait.DeserializeEps.html#method.deserialize_eps_unchecked
