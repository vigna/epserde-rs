//! Pointer chase on a `Vec<Vec<u64>>`, one separate benchmark per
//! representation (native `Vec<Vec<u64>>`, ε-serde's ε-copy `Vec<&[u64]>`,
//! rkyv's `ArchivedVec<ArchivedVec<u64>>`): a chase `x = successors(x)[i % d]`
//! over a random `d`-regular digraph built from random cyclic permutations
//! (dependent accesses, latency-bound).
//!
//! Every access goes through the successor-list pointer (no caching of
//! resolved slices), and indices are passed through `black_box` so the
//! compiler cannot hoist or batch resolutions.
//!
//! Environment: `KTH_SIZES` (comma-separated node counts; by default 1 000
//! nodes, where the structure is in L1), `KTH_DIR` (where the serialized files
//! go, default the system temp dir), `KTH_MMAP` (memory-map the files instead
//! of reading them into RAM).

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use epserde_rkyv_bench::{Fixture, Graph, random_regular};

const DEGREE: usize = 20;
const STEPS: usize = 1 << 20;
const DEFAULT_CHASE_SIZES: &[usize] = &[1_000];

fn config(default_sizes: &[usize]) -> (Vec<usize>, std::path::PathBuf, bool) {
    let sizes = match std::env::var("KTH_SIZES") {
        Ok(s) => s
            .split(',')
            .map(|x| x.trim().parse().expect("size"))
            .collect(),
        Err(_) => default_sizes.to_vec(),
    };
    let dir = std::env::var_os("KTH_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    (sizes, dir, std::env::var_os("KTH_MMAP").is_some())
}

/// Follows `STEPS` successors from node 0, taking the `i % DEGREE`-th at
/// step `i`; each step depends on the previous one.
#[inline(never)]
fn chase<G: Graph + ?Sized>(g: &G) -> u64 {
    let mut x = 0usize;
    for i in 0..STEPS {
        x = g.successors(black_box(x))[i % DEGREE] as usize;
    }
    x as u64
}

fn bench_chase(c: &mut Criterion) {
    let (sizes, dir, mmap) = config(DEFAULT_CHASE_SIZES);
    let mut group = c.benchmark_group("pointer_chase");
    group.throughput(Throughput::Elements(STEPS as u64));
    group.sample_size(20);
    for &n in &sizes {
        let graph = random_regular(n, DEGREE, 0);
        let fixture = Fixture::new(graph, &dir, mmap).expect("fixture");
        let native = &fixture.graph;
        let eps = fixture.eps();
        let rkyv = fixture.rkyv();
        let expected = chase(native);
        assert_eq!(chase(eps), expected);
        assert_eq!(chase(rkyv), expected);

        group.bench_function(BenchmarkId::new("native", n), |b| {
            b.iter(|| chase(black_box(native)))
        });
        group.bench_function(BenchmarkId::new("epserde", n), |b| {
            b.iter(|| chase(black_box(eps)))
        });
        group.bench_function(BenchmarkId::new("rkyv", n), |b| {
            b.iter(|| chase(black_box(rkyv)))
        });
    }
    group.finish();
}

criterion_group!(benches, bench_chase);
criterion_main!(benches);
