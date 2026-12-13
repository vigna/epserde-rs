# ε-serde vs rkyv: pointer chase

This crate contains the pointer chase of the section "Performance" of the paper
"ε-serde: A Framework for ε-copy Deserialization". It measures the cost of a
single resolution of a relative pointer of rkyv, against ε-serde's ε-copy
deserialization, which builds ordinary references into the buffer once.

## The benchmark

The structure is a `Vec<Vec<u64>>` of 1 000 vectors of 20 elements, which fits
the cache. The vector of index `u` contains the images of `u` under 20
independent random cyclic permutations of the indices (generated with Sattolo's
algorithm), so that the chase does not fall into a short cycle.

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

## Running

```sh
KTH_SIZES=1000 KTH_MMAP=1 cargo bench --bench kth -- pointer_chase
```

The file `.cargo/config.toml` compiles the benchmark with
`-C target-cpu=native`, and `Cargo.lock` fixes the versions of the
dependencies used in the paper. `KTH_MMAP` memory-maps the serialized files, as in the
paper; without it they are read into memory. `KTH_DIR` sets the directory of
the files (by default, the system temporary directory). Pin the benchmark to a
core of an otherwise idle machine (e.g., with `taskset -c 2`).

Timings of this kind depend on where the linker places the code and the kernel
places the stack: a single build can move the result by several percentage
points. The results below were thus obtained with `measure.py`, the driver of
the Elias–Fano benchmark of the paper, which builds the benchmark ten times,
each time with the functions laid out in a different pseudorandom order, and
launches each build twice, pinned to a core, in an empty environment:

```sh
../sux-rs-rkyv/epserde/measure.py --root . --bench kth --features "" \
    --filter pointer_chase --env KTH_SIZES=1000 --env KTH_MMAP=1 \
    --warm-up-time 3 --measurement-time 5 runs/chase
```

The path is that of the supplementary material of the paper; in the
repositories, `measure.py` is in the directory `epserde` of the branch `rkyv`
of [sux-rs]. It needs Linux, `taskset`, and lld as the linker. The timings are
then extracted from the criterion tree with `extract_samples.py`, in the same
directory:

```sh
../sux-rs-rkyv/epserde/extract_samples.py runs/chase/criterion -o chase.json
```

The time of a representation in a launch is criterion's mean point estimate;
the time of a representation is the median over the twenty launches.

## Results

The benchmark was compiled by `rustc` 1.100.1 with `-C target-cpu=native`, with
ε-serde 0.13.2, rkyv 0.8.18, and criterion 0.8.2, and run under Linux on 4 kB
pages, pinned to core 2, with the `performance` governor:

| Processor | System | Clock |
|---|---|---|
| Intel Core i7-12700KF | Fedora 43, Linux 6.19.14 | 3.6 GHz |
| AMD EPYC 9R45 (EC2 `m8a.metal-24xl`) | Amazon Linux 2023, Linux 6.18.62 | 4.5 GHz |
| Intel Xeon E-2388G | Fedora 45, Linux 7.3.3 | 3.2 GHz |

Nanoseconds per step (median of twenty launches), and overhead of rkyv with
respect to ε-serde:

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

[sux-rs]: https://github.com/vigna/sux-rs
