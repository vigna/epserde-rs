# ε-serde vs rkyv: the cost of position independence

These benchmarks measure the cost of using a zero-copy rkyv archive in place,
compared with an image of the same structure ε-copy deserialized by ε-serde.
An ε-serde image contains no pointers, and ε-copy deserialization builds
ordinary references into the buffer, once; an rkyv archive contains relative
pointers, which make it position independent, but must be resolved at each
access.

There are two benchmarks, each a standalone crate with its own `Cargo.lock`,
which fixes the versions of the dependencies used for the results below, and
its own `.cargo/config.toml`, which compiles it with `-C target-cpu=native`:

- `elias_fano/`: queries on the Elias–Fano representation of monotone
  sequences of the [sux] crate;
- the crate in this directory: a pointer chase on a `Vec<Vec<u64>>`.

The directory `scripts` contains the tools to measure, extract the timings and
draw the figure, and the directory `data` the raw timings of the results below.

## Elias–Fano queries

The structure is the Elias–Fano representation of monotone sequences of
[sux]: a sequence of _n_ integers is stored as an array containing the _ℓ_
lower bits of each element and a bit vector for the remaining upper bits,
with auxiliary structures for selection. Each sequence consists of _n_
pseudorandom integers smaller than 2^_ℓ_ · _n_, for _n_ ∈ {2²⁰, 2³⁰} and
_ℓ_ ∈ {2, 4, 8, 16}, and the arguments of the queries are pseudorandom
(2²⁰ pregenerated arguments are used cyclically). Four queries are timed:
`get` (the _i_-th element), `succ` and `pred` (the successor and the
predecessor of a value), and `rank` (the number of elements smaller than a
value), in their unchecked versions, on three representations of the same
structure:

- `unaligned`: the structure in memory;
- `eps`: a memory-mapped ε-serde image, ε-copy deserialized;
- `rkyv`: a memory-mapped rkyv archive, accessed in place with
  `access_unchecked`.

For ε-serde nothing had to be written: the deserialized value is the same
structure with slices in place of vectors, and the queries run the code of the
in-memory structure. rkyv exposes instead an archived type that implements
none of the methods of the structure, and the simple strategy of rebuilding
the in-memory structure from the archive at each call, and delegating to its
methods, makes each query pay for the substructures it does not read. The rkyv
support of sux used here (tag `rkyv-bench` of [sux-rs], file
`src/rkyv_view.rs`) provides instead views that convert, at each call, only
the fields that a method reads.

To run the benchmark:

```sh
cd elias_fano
cargo bench --bench bench_elias_fano
```

The environment variable `EF_BENCH_CONFIGS` selects the configurations (e.g.,
`1M` for the four with 2²⁰ elements, or `1M/8,1G/8`), and `EF_BENCH_GROUPS`
the benchmark groups (e.g., `ef_get_unchecked,ef_rank_unchecked`). The
benchmark contains also groups for the checked queries and for construction,
and an `aligned` representation, which are not part of the results below. The
configurations with 2³⁰ elements need tens of gigabytes of memory, and some
time to be built.

## Pointer chase

The structure is a `Vec<Vec<u64>>` of 1 000 vectors of 20 elements, which fits
the cache. The vector of index `u` contains the images of `u` under 20 random
permutations of the indices, so that the chase does not fall into a short cycle:
the first one is a random cyclic permutation (generated with Sattolo's
algorithm), and each other permutation is the composition of the previous one
with an independent random cyclic permutation.

The chase starts from index 0, and at step `i` reads the element of index
`i % 20` of the current vector, which becomes the index of the next vector:
each step reads from the vector whose index is the value read by the previous
step, so it has to wait for the resolution of a relative pointer. A run
consists of 2²⁰ steps, and the index of every step goes through `black_box`,
so no resolved slice can be cached.

The structure is serialized by both libraries, and the chase is timed on three
representations:

- `native`: the `Vec<Vec<u64>>` in memory;
- `epserde`: the ε-copy deserialized form, a `Vec<&[u64]>` whose references
  point into the ε-serde image;
- `rkyv`: the archived form, an `ArchivedVec<ArchivedVec<u64>>` accessed in
  place with `access_unchecked` (rkyv is built with the feature
  `pointer_width_64`, so each vector is a 64-bit relative offset and a 64-bit
  length).

To run the benchmark, from this directory:

```sh
KTH_SIZES=1000 KTH_MMAP=1 cargo bench --bench kth -- pointer_chase
```

`KTH_MMAP` memory-maps the serialized files; without it they are read into
memory. `KTH_DIR` sets the directory of the files (by default, the system
temporary directory).

## Measurement protocol

Timings of this kind depend on where the linker places the code and the kernel
places the stack and the memory of each process: a single build launched once
can move a difference between two representations by several percentage
points. The results below were thus obtained with `scripts/measure.py`, which
builds a benchmark ten times, each time with the functions laid out in a
different pseudorandom order (`--shuffle-sections` of lld), and launches each
build twice, pinned to a core, in an empty environment. The time of a
benchmark in a launch is criterion's mean point estimate, and the time of a
benchmark is the median over the twenty launches.

`measure.py` needs Linux, `taskset`, and lld as the linker (the default of the
Rust toolchain on x86-64 Linux), on a machine that is doing nothing else;
`--help` describes its options. From this directory, the Elias–Fano benchmark
is measured (in a few hours) with

```sh
scripts/measure.py runs/ef
```

and the pointer chase (in a few minutes) with

```sh
scripts/measure.py --root . --bench kth --features "" \
    --filter pointer_chase --env KTH_SIZES=1000 --env KTH_MMAP=1 \
    --warm-up-time 3 --measurement-time 5 runs/chase
```

An interrupted run is resumed by the same command, provided that the machine,
the toolchain, and the crate have not changed. The timings of all launches are
then extracted from the criterion tree into a single file, in the format of the
files in `data`:

```sh
scripts/extract_samples.py runs/ef/criterion -o ef.json
```

The file maps each benchmark (e.g., `ef_rank_unchecked/rkyv/1G_l=8`) to the
`times` and `iters` criterion recorded in each launch; dividing elementwise
gives nanoseconds per query (or per iteration of 2²⁰ steps, for the pointer
chase).

`scripts/plot_rkyv_overhead.py` draws, from one or more such files of the
Elias–Fano benchmark, the overhead of rkyv with respect to ε-serde, one panel
per file; it needs Python 3 with matplotlib and numpy, and the STIX Two Text
face, either installed or from TeX Live (package `stix2-otf`). The figure of
the results below is drawn with

```sh
scripts/plot_rkyv_overhead.py data/blew.json data/epyc.json data/nexus.json \
    --title "Intel Core i7-12700KF" --title "AMD EPYC 9R45" \
    --title "Intel Xeon E-2388G" -o rkyv_ef
```

## Results

The benchmarks were compiled by `rustc` 1.100.1 with `-C target-cpu=native`,
with ε-serde 0.13.2 and rkyv 0.8.18, and run under Linux on 4 kB pages
(transparent huge pages only on request), pinned to core 2, with the
`performance` governor. The two Intel machines ran with turbo off.

| Processor | System | Clock |
|---|---|---|
| Intel Core i7-12700KF | Fedora 43, Linux 6.19.14 | 3.6 GHz |
| AMD EPYC 9R45 (EC2 `m8a.metal-24xl`) | Amazon Linux 2023, Linux 6.18.62 | 4.5 GHz |
| Intel Xeon E-2388G | Fedora 45, Linux 7.3.3 | 3.2 GHz |

The Xeon is a shared machine: the processor time used outside the core of the
benchmark was recorded throughout, and no launch overlapped another job for
more than two minutes.

### Elias–Fano queries

The files `data/blew.json` (Core i7, 2026-12-04 21:10 to 2026-12-05 03:03 UTC),
`data/epyc.json` (EPYC, 2026-12-03 23:37 to 2026-12-04 03:57 UTC), and
`data/nexus.json` (Xeon, 2026-12-05 13:48 to 19:52 UTC) hold 96 benchmarks
each (two sizes, four widths, four queries, and three representations), each
with twenty launches of 100 timings. The benchmark used criterion 0.7.0.

Overhead of the rkyv archive with respect to the ε-serde image, in percent:
mean over the four widths [minimum, maximum].

| | `get` | `succ` | `pred` | `rank` |
|---|---|---|---|---|
| Core i7, 2²⁰ | 4.6 [4.4, 4.7] | 13.0 [12.1, 13.9] | 10.8 [10.5, 11.3] | 12.1 [11.8, 12.4] |
| Core i7, 2³⁰ | 21.1 [21.0, 21.4] | 22.5 [21.8, 23.5] | 13.7 [10.2, 19.8] | 12.8 [11.7, 14.2] |
| EPYC, 2²⁰ | 8.8 [8.5, 9.5] | 12.2 [11.7, 13.1] | 10.9 [10.3, 11.9] | 11.7 [11.6, 11.9] |
| EPYC, 2³⁰ | 14.7 [14.5, 14.9] | 7.9 [7.4, 8.6] | 4.2 [3.3, 4.9] | 11.8 [11.6, 12.2] |
| Xeon, 2²⁰ | 8.1 [7.8, 8.2] | 8.4 [7.8, 9.7] | 7.7 [7.2, 8.5] | 7.5 [7.1, 8.0] |
| Xeon, 2³⁰ | 6.4 [5.0, 7.6] | 6.2 [5.7, 6.9] | 3.7 [3.5, 3.9] | 6.7 [6.2, 7.4] |

Nanoseconds per query on the ε-serde image (mean over the four widths):

| | `get` | `succ` | `pred` | `rank` |
|---|--:|--:|--:|--:|
| Core i7, 2²⁰ | 16.7 | 28.7 | 33.8 | 31.7 |
| Core i7, 2³⁰ | 68.4 | 120.1 | 140.8 | 110.5 |
| EPYC, 2²⁰ | 10.9 | 20.3 | 23.8 | 22.3 |
| EPYC, 2³⁰ | 55.9 | 108.4 | 119.3 | 92.0 |
| Xeon, 2²⁰ | 18.4 | 32.6 | 38.1 | 35.2 |
| Xeon, 2³⁰ | 66.2 | 115.0 | 124.9 | 105.1 |

Queries on the ε-serde image run at the speed of the in-memory structure the
image was serialized from: in every configuration the two differ by less than
2%, and on average (over queries and widths) by +0.2% at 2²⁰ and +0.9% at 2³⁰
on the Core i7, −0.3% and −0.2% on the EPYC, and −0.4% and +0.7% on the Xeon.
Queries on the rkyv archive are slower, on average over the four widths, by 5%
to 23% on the Core i7, by 4% to 15% on the EPYC, and by 4% to 8% on the Xeon.

The protocol matters: on the EPYC, a single launch would have given for `get`
at 2²⁰ with _ℓ_ = 8 an rkyv overhead between 0.0% and 14.6%, depending on the
build (the median is 7.9%, and the two launches of a build agree within a
point); on the Core i7, between 2.7% and 6.5%; on the Xeon, between 6.7% and
10.5%.

### Pointer chase

The files `data/blew_chase.json` (Core i7, 2026-12-05 03:03 to 03:16 UTC),
`data/epyc_chase.json` (EPYC, 2026-12-04 03:59 to 04:11 UTC), and
`data/nexus_chase.json` (Xeon, 2026-12-05 19:52 to 20:06 UTC) hold three
benchmarks each, each with twenty launches of 20 timings. The benchmark used
criterion 0.8.2.

Nanoseconds per step, and overhead of rkyv with respect to ε-serde:

| Processor | native | ε-serde | rkyv | rkyv overhead |
|---|--:|--:|--:|--:|
| Intel Core i7-12700KF | 6.54 | 5.78 | 6.04 | 4.5% |
| AMD EPYC 9R45 | 4.80 | 4.24 | 4.46 | 5.0% |
| Intel Xeon E-2388G | 6.69 | 6.17 | 6.40 | 3.8% |

On all three machines rkyv is 4% to 5% slower: each step waits for the
resolution of a relative pointer, which costs an additional addition on the
critical path. The in-memory `Vec<Vec<u64>>` is the slowest representation, as
each of its vectors is a separate allocation described by a 24-byte header
(pointer, capacity, and length), whereas the vectors of the ε-serde image and
of the rkyv archive are contiguous, and described by 16-byte headers.

[sux]: https://crates.io/crates/sux
[sux-rs]: https://github.com/vigna/sux-rs
