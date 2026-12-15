use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, BenchmarkId, Criterion, criterion_group};
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use std::hint::black_box;
use sux::dict::EliasFanoConcurrentBuilder;
use sux::prelude::*;
use sux::traits::{IndexedSeq, Pred, PredUnchecked, Succ, SuccUnchecked, TryIntoUnaligned};

/// Number of pregenerated queries (must be a power of 2 for masking).
const NUM_QUERIES: usize = 1 << 20;
const QUERY_MASK: usize = NUM_QUERIES - 1;

/// The environment variable overriding [`DEFAULT_CONFIGS`].
const CONFIGS_VAR: &str = "EF_BENCH_CONFIGS";

/// The default (n, l) pairs: element count (power of 2) and desired number of
/// lower bits. The upper bound u = 2^l * n is chosen so that
/// l = floor(log₂(u/n)).
const DEFAULT_CONFIGS: &[(usize, usize)] = &[
    (1 << 20, 2),
    (1 << 20, 4),
    (1 << 20, 8),
    (1 << 20, 16),
    (1 << 30, 2),
    (1 << 30, 4),
    (1 << 30, 8),
    (1 << 30, 16),
];

/// The numbers of lower bits used for a term of [`CONFIGS_VAR`] that specifies
/// an element count only.
const DEFAULT_LS: &[usize] = &[2, 4, 8, 16];

/// Returns the configurations to benchmark.
///
/// These are [`DEFAULT_CONFIGS`], unless the environment variable
/// [`EF_BENCH_CONFIGS`](CONFIGS_VAR) is set, in which case it is parsed as a
/// comma-separated list of terms, each either an element count, which is
/// expanded over [`DEFAULT_LS`], or an element count and a number of lower
/// bits separated by a slash. Element counts must be powers of two, and can be
/// written as a plain number or with a `K`, `M` or `G` suffix. For example,
/// `1M` selects the four small configurations, and `1M/8,1G/8` selects one
/// small and one large configuration.
///
/// The whole run uses a single list, so the variable is parsed once.
fn configs() -> &'static [(usize, usize)] {
    static CONFIGS: std::sync::OnceLock<Vec<(usize, usize)>> = std::sync::OnceLock::new();
    CONFIGS.get_or_init(|| match std::env::var(CONFIGS_VAR) {
        Err(_) => DEFAULT_CONFIGS.to_vec(),
        Ok(spec) => {
            let mut configs = vec![];
            for term in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                match term.split_once('/') {
                    None => configs.extend(DEFAULT_LS.iter().map(|&l| (parse_n(term), l))),
                    Some((n, l)) => configs.push((
                        parse_n(n),
                        l.trim()
                            .parse()
                            .unwrap_or_else(|_| panic!("{CONFIGS_VAR}: invalid lower bits `{l}`")),
                    )),
                }
            }
            assert!(
                !configs.is_empty(),
                "{CONFIGS_VAR} selects no configuration"
            );
            configs
        }
    })
}

/// The environment variable selecting the benchmark groups to run.
const GROUPS_VAR: &str = "EF_BENCH_GROUPS";

/// Returns whether the benchmark group with the given name has to be run.
///
/// All groups are run, unless the environment variable
/// [`EF_BENCH_GROUPS`](GROUPS_VAR) is set, in which case it is parsed as a
/// comma-separated list of group names (e.g., `ef_get_unchecked,ef_rank`),
/// and only the groups in the list are run.
///
/// A Criterion filter skips the measurements of the benchmarks it does not
/// select, but not the code around them, so every group would still build
/// its structures, which takes minutes for the largest configurations: a
/// group that is not selected returns immediately instead.
fn group_enabled(name: &str) -> bool {
    match std::env::var(GROUPS_VAR) {
        Err(_) => true,
        Ok(spec) => spec.split(',').any(|g| g.trim() == name),
    }
}

/// Parses an element count, which must be a power of two, possibly written
/// with a `K`, `M` or `G` suffix.
fn parse_n(s: &str) -> usize {
    let s = s.trim();
    let (digits, unit) = match s.chars().last() {
        Some('K' | 'k') => (&s[..s.len() - 1], 1 << 10),
        Some('M' | 'm') => (&s[..s.len() - 1], 1 << 20),
        Some('G' | 'g') => (&s[..s.len() - 1], 1 << 30),
        _ => (s, 1),
    };
    let n = digits
        .trim()
        .parse::<usize>()
        .unwrap_or_else(|_| panic!("{CONFIGS_VAR}: invalid element count `{s}`"))
        * unit;
    assert!(
        n.is_power_of_two(),
        "{CONFIGS_VAR}: element count `{s}` is not a power of two"
    );
    n
}

/// Returns a compact label for an element count, such as `1M` or `1G`.
fn n_label(n: usize) -> String {
    for (suffix, unit) in [("G", 1usize << 30), ("M", 1 << 20), ("K", 1 << 10)] {
        if n >= unit && n % unit == 0 {
            return format!("{}{}", n / unit, suffix);
        }
    }
    n.to_string()
}

/// The high bits of the structure under test.
type High = SelectZeroAdaptConst<
    SelectAdaptConst<BitVec<Box<[usize]>>, Box<[usize]>, 12, 3>,
    Box<[usize]>,
    12,
    3,
>;

type EfAligned = EliasFano<u64, High>;

/// The unaligned counterpart of [`EfAligned`], which is what the serialized
/// images hold: an image is written once and read back many times, so the
/// faster [unaligned access] is what one would store.
///
/// [unaligned access]: BitFieldVec::get_unaligned
type EfUnaligned = EliasFano<u64, High, BitFieldVecU<Box<[u64]>>>;

/// The rkyv-archived counterpart of [`EfUnaligned`].
#[cfg(feature = "rkyv")]
type ArchivedEfUnaligned =
    sux::dict::elias_fano::ArchivedEliasFano<u64, High, BitFieldVecU<Box<[u64]>>>;

/// Build an Elias–Fano structure with `n` elements and `l` lower bits.
/// Returns the structure and the first/last values in the monotone sequence.
fn build_ef(n: usize, l: usize) -> (EfAligned, u64, u64) {
    let u = (1u64 << l) * n as u64;
    let mut rng = SmallRng::seed_from_u64(0);
    let mut values: Vec<u64> = (0..n).map(|_| rng.random_range(0..u)).collect();
    values.sort_unstable();

    let first = values[0];
    let last = values[n - 1];

    let mut builder = EliasFanoBuilder::new(n, u);
    for &v in &values {
        builder.push(v);
    }
    drop(values);

    let ef = unsafe {
        builder
            .build()
            .map_high_bits(|h| SelectZeroAdaptConst::new(SelectAdaptConst::new(h)))
    };
    (ef, first, last)
}

/// Generate `NUM_QUERIES` random indices in [0, n) using bit masking.
fn gen_indices(n: usize) -> Vec<usize> {
    let mask = n - 1; // n is a power of 2
    let mut rng = SmallRng::seed_from_u64(1);
    (0..NUM_QUERIES)
        .map(|_| rng.random::<u64>() as usize & mask)
        .collect()
}

/// Generate `NUM_QUERIES` random values suitable for succ/pred queries.
/// All values are in [first, u/2), well within the valid range.
fn gen_values(n: usize, l: usize, first: u64) -> Vec<u64> {
    let u = (1u64 << l) * n as u64;
    let mask = (u >> 1) - 1;
    let mut rng = SmallRng::seed_from_u64(2);
    (0..NUM_QUERIES)
        .map(|_| (rng.random::<u64>() & mask).max(first))
        .collect()
}

/// Benchmarks a single operation on a single representation of the structure.
///
/// Each iteration performs one operation, cycling through the pregenerated
/// query array using a counter and masking.
///
/// Criterion calls the benchmark closure once per sample, and its samples
/// have increasing lengths. The counter is thus carried over from a sample to
/// the next: restarting it would make every sample repeat the same first
/// queries, and on a structure that does not fit the cache the short samples
/// would find the lines they need still cached.
fn bench_arm<E, Q: Copy, R>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    param: &str,
    queries: &[Q],
    ef: &E,
    op: impl Fn(&E, Q) -> R,
) {
    let mut start = 0usize;
    group.bench_function(BenchmarkId::new(name, param), |b| {
        let mut ctr = start;
        b.iter(|| {
            let q = queries[ctr & QUERY_MASK];
            ctr = ctr.wrapping_add(1);
            black_box(op(ef, q))
        });
        start = ctr;
    });
}

// Serialized images of the structures under test.
//
// Building a configuration is expensive (the largest one sorts eight gigabytes
// of values), and so is writing it out, so each configuration is serialized
// once and the images are reused by every benchmark. The native structure is
// still rebuilt by each benchmark, so at most one configuration is resident at
// a time.

#[cfg(any(all(feature = "epserde", feature = "mmap"), feature = "rkyv"))]
mod images {
    use super::EfUnaligned;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    /// The paths of the serialized images of one configuration.
    pub struct Images {
        /// The ε-serde image.
        #[cfg(all(feature = "epserde", feature = "mmap"))]
        pub eps: PathBuf,
        /// The rkyv image.
        #[cfg(feature = "rkyv")]
        pub rkyv: PathBuf,
    }

    /// The temporary directory containing the images, created by the first
    /// call to [`images`] and deleted by [`Cleanup`].
    static DIR: Mutex<Option<tempfile::TempDir>> = Mutex::new(None);

    /// Returns the images of the given configuration, writing them out on the
    /// first call.
    ///
    /// The images are leaked so that they can be borrowed by every benchmark;
    /// they are just paths, and the temporary directory containing the files
    /// is deleted by [`Cleanup`].
    pub fn images(n: usize, l: usize, ef: &EfUnaligned) -> &'static Images {
        static CACHE: OnceLock<Mutex<BTreeMap<(usize, usize), &'static Images>>> = OnceLock::new();

        let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
        let mut cache = cache.lock().unwrap();
        if let Some(images) = cache.get(&(n, l)) {
            return images;
        }

        let mut dir = DIR.lock().unwrap();
        let dir =
            dir.get_or_insert_with(|| tempfile::tempdir().expect("cannot create a temporary dir"));
        let images = Box::leak(Box::new(Images {
            #[cfg(all(feature = "epserde", feature = "mmap"))]
            eps: {
                let path = dir.path().join(format!("ef-{n}-{l}.eps"));
                unsafe { epserde::ser::Serialize::store(ef, &path) }
                    .expect("cannot write the ε-serde image");
                path
            },
            #[cfg(feature = "rkyv")]
            rkyv: {
                use std::io::Write;
                let path = dir.path().join(format!("ef-{n}-{l}.rkyv"));
                let file = std::fs::File::create(&path).expect("cannot create the rkyv image");
                let writer = rkyv::api::high::to_bytes_in::<_, rkyv::rancor::Error>(
                    ef,
                    rkyv::ser::writer::IoWriter::new(std::io::BufWriter::new(file)),
                )
                .expect("cannot write the rkyv image");
                writer
                    .into_inner()
                    .flush()
                    .expect("cannot flush the rkyv image");
                path
            },
        }));

        // `ef` is unused if neither format is enabled, which cannot happen
        // here, but silences the compiler in exotic feature combinations.
        let _ = ef;

        cache.insert((n, l), images);
        images
    }

    /// Deletes when dropped the temporary directory containing the images.
    ///
    /// A static is never dropped, so the directory has to be deleted
    /// explicitly once all benchmarks have been run, also if one of them
    /// panics: the images of the largest configurations take gigabytes.
    pub struct Cleanup;

    impl Drop for Cleanup {
        fn drop(&mut self) {
            // This code might be executed during unwinding, so it must not
            // panic: the mutex is poisoned if writing an image failed
            let dir = DIR.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(Err(e)) = dir.map(|dir| dir.close()) {
                eprintln!("cannot delete the temporary dir: {e}");
            }
        }
    }
}

/// Memory-maps a file for rkyv zero-copy access.
///
/// The mapping is page-aligned, which satisfies the alignment required by the
/// archived structure.
#[cfg(feature = "rkyv")]
fn mmap_file(path: &std::path::Path) -> mmap_rs::Mmap {
    let file = std::fs::File::open(path).expect("cannot open the rkyv image");
    let len = file.metadata().expect("cannot stat the rkyv image").len() as usize;
    unsafe {
        mmap_rs::MmapOptions::new(len)
            .expect("cannot set up the mapping")
            .with_file(&file, 0)
            .map()
            .expect("cannot map the rkyv image")
    }
}

/// Benchmarks one operation on all available representations of the structure.
///
/// The `index` variant generates index queries, the `value` variant generates
/// value queries. The four representations are the in-memory structure
/// (`aligned`), its unaligned variant (`unaligned`), the ε-copy deserialized
/// ε-serde image (`eps`), and the zero-copy rkyv archive (`rkyv`), the last
/// two being read from a memory-mapped file. Both images hold the unaligned
/// structure, so `unaligned` is their in-memory term of comparison.
macro_rules! bench_ef {
    ($queries:ident, $fn_name:ident, $group_name:expr, |$ef:ident, $q:ident| $op:expr) => {
        fn $fn_name(c: &mut Criterion) {
            if !group_enabled($group_name) {
                return;
            }
            let mut group = c.benchmark_group($group_name);
            for &(n, l) in configs() {
                let (ef, first, _) = build_ef(n, l);
                let queries = $queries(n, l, first);
                let param = format!("{}/l={}", n_label(n), l);
                let _ = first;

                bench_arm(&mut group, "aligned", &param, &queries, &ef, |$ef, $q| $op);

                // The serialized images, and so the `eps` and `rkyv` arms,
                // hold the unaligned structure.
                let ef = ef.try_into_unaligned().unwrap();

                bench_arm(&mut group, "unaligned", &param, &queries, &ef, |$ef, $q| {
                    $op
                });

                #[cfg(any(all(feature = "epserde", feature = "mmap"), feature = "rkyv"))]
                let images = images::images(n, l, &ef);

                #[cfg(all(feature = "epserde", feature = "mmap"))]
                {
                    // Like the rkyv archive below, the image is used from a
                    // mapping of its file (`load_mmap` would instead copy it
                    // into anonymous memory).
                    let case = unsafe {
                        <EfUnaligned as epserde::deser::Deserialize>::mmap(
                            &images.eps,
                            epserde::deser::Flags::empty(),
                        )
                    }
                    .expect("cannot map the ε-serde image");
                    bench_arm(
                        &mut group,
                        "eps",
                        &param,
                        &queries,
                        case.uncase(),
                        |$ef, $q| $op,
                    );
                }

                #[cfg(feature = "rkyv")]
                {
                    let map = mmap_file(&images.rkyv);
                    // SAFETY: the image was written by serializing an `EfUnaligned`.
                    let archived = unsafe { rkyv::access_unchecked::<ArchivedEfUnaligned>(&map) };
                    bench_arm(&mut group, "rkyv", &param, &queries, archived, |$ef, $q| {
                        $op
                    });
                }
            }
            group.finish();
        }
    };
}

/// Adapts [`gen_indices`] to the signature expected by [`bench_ef`].
fn indices(n: usize, _l: usize, _first: u64) -> Vec<usize> {
    gen_indices(n)
}

/// Adapts [`gen_values`] to the signature expected by [`bench_ef`].
fn values(n: usize, l: usize, first: u64) -> Vec<u64> {
    gen_values(n, l, first)
}

bench_ef!(
    indices,
    bench_get_unchecked,
    "ef_get_unchecked",
    |ef, i| unsafe { IndexedSeq::get_unchecked(ef, i) }
);

bench_ef!(indices, bench_get, "ef_get", |ef, i| IndexedSeq::get(ef, i));

bench_ef!(
    values,
    bench_succ_unchecked,
    "ef_succ_unchecked",
    |ef, v| unsafe { SuccUnchecked::succ_unchecked::<false>(ef, v) }
);

bench_ef!(values, bench_succ, "ef_succ", |ef, v| Succ::succ(ef, v));

bench_ef!(
    values,
    bench_pred_unchecked,
    "ef_pred_unchecked",
    |ef, v| unsafe { PredUnchecked::pred_unchecked::<false>(ef, v) }
);

bench_ef!(values, bench_pred, "ef_pred", |ef, v| Pred::pred(ef, v));

bench_ef!(
    values,
    bench_rank_unchecked,
    "ef_rank_unchecked",
    |ef, v| unsafe { PredUnchecked::rank_unchecked(ef, v) }
);

bench_ef!(values, bench_rank, "ef_rank", |ef, v| Pred::rank(ef, v));

fn bench_build_sequential(c: &mut Criterion) {
    if !group_enabled("ef_build_seq") {
        return;
    }
    let mut group = c.benchmark_group("ef_build_seq");
    for &(n, l) in configs() {
        let u = (1u64 << l) * n as u64;
        let mut rng = SmallRng::seed_from_u64(0);
        let mut values: Vec<u64> = (0..n).map(|_| rng.random_range(0..u)).collect();
        values.sort_unstable();
        let param = format!("{}/l={}", n_label(n), l);

        group.bench_function(BenchmarkId::new("push", &param), |b| {
            b.iter(|| {
                let mut builder = EliasFanoBuilder::new(n, u);
                for &v in &values {
                    builder.push(v);
                }
                black_box(builder.build());
            })
        });
    }
    group.finish();
}

fn bench_build_concurrent(c: &mut Criterion) {
    if !group_enabled("ef_build_conc") {
        return;
    }
    let thread_counts = [4, 8, 16];
    let mut group = c.benchmark_group("ef_build_conc");
    for &(n, l) in configs() {
        let u = (1u64 << l) * n as u64;
        let mut rng = SmallRng::seed_from_u64(0);
        let mut values: Vec<u64> = (0..n).map(|_| rng.random_range(0..u)).collect();
        values.sort_unstable();

        for num_threads in thread_counts {
            let param = format!("{}/l={}/t={}", n_label(n), l, num_threads);
            let chunk_size = n.div_ceil(num_threads);
            let chunks: Vec<(usize, &[u64])> = values
                .chunks(chunk_size)
                .enumerate()
                .map(|(i, chunk)| (i * chunk_size, chunk))
                .collect();

            group.bench_function(BenchmarkId::new("set", &param), |b| {
                b.iter(|| {
                    let efcb = EliasFanoConcurrentBuilder::new(n, u);
                    std::thread::scope(|s| {
                        for &(start, chunk) in &chunks {
                            let efcb = &efcb;
                            s.spawn(move || {
                                for (j, &v) in chunk.iter().enumerate() {
                                    unsafe { efcb.set(start + j, v) };
                                }
                            });
                        }
                    });
                    black_box(efcb.build());
                })
            });
        }
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_get_unchecked,
    bench_get,
    bench_succ_unchecked,
    bench_succ,
    bench_pred_unchecked,
    bench_pred,
    bench_rank_unchecked,
    bench_rank,
    bench_build_sequential,
    bench_build_concurrent,
);

// What `criterion_main!(benches)` expands to, plus the deletion of the
// serialized images.
fn main() {
    #[cfg(any(all(feature = "epserde", feature = "mmap"), feature = "rkyv"))]
    let _cleanup = images::Cleanup;
    benches();
    Criterion::default().configure_from_args().final_summary();
}
