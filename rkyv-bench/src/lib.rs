//! Representations, generator, and loading helpers for the ε-serde vs rkyv
//! pointer chase.

use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

use anyhow::{Context, Result};
use epserde::prelude::*;
use rand::{Rng, SeedableRng, rngs::SmallRng};
use rkyv::{rancor::Error as RkyvError, util::AlignedVec, vec::ArchivedVec};

/// Minimal read-only graph interface shared by the three representations.
pub trait Graph {
    fn num_nodes(&self) -> usize;
    fn successors(&self, node: usize) -> &[u64];
}

impl Graph for Vec<Vec<u64>> {
    #[inline(always)]
    fn num_nodes(&self) -> usize {
        self.len()
    }
    #[inline(always)]
    fn successors(&self, node: usize) -> &[u64] {
        &self[node]
    }
}

/// ε-serde's ε-copy deserialization type for `Vec<Vec<u64>>`.
impl Graph for Vec<&[u64]> {
    #[inline(always)]
    fn num_nodes(&self) -> usize {
        self.len()
    }
    #[inline(always)]
    fn successors(&self, node: usize) -> &[u64] {
        self[node]
    }
}

/// rkyv's archived type for `Vec<Vec<u64>>` (with default features, archived
/// `u64` is a native `u64`).
impl Graph for ArchivedVec<ArchivedVec<u64>> {
    #[inline(always)]
    fn num_nodes(&self) -> usize {
        self.len()
    }
    #[inline(always)]
    fn successors(&self, node: usize) -> &[u64] {
        self[node].as_slice()
    }
}

/// Random `degree`-regular digraph whose successor lists are the images of the
/// node under `degree` random permutations. The first one is a random cyclic
/// permutation (Sattolo's algorithm), and each other permutation is the
/// composition of the previous one with an independent random cyclic
/// permutation (so in general it is not cyclic, and it is not independent of the
/// previous one). Following the `i % degree`-th successor at step `i` applies the
/// composition of the permutations every `degree` steps, so the chase does not
/// fall into a short cycle: with degree 1 it visits all nodes, and in general
/// the cycle through node 0 has expected length about `n / 2`. Independent
/// uniform successors would instead trap the chase in a cycle of about
/// `sqrt(n * degree)` states, which fits in cache.
pub fn random_regular(n: usize, degree: usize, seed: u64) -> Vec<Vec<u64>> {
    let mut rng = SmallRng::seed_from_u64(seed);
    let mut graph: Vec<Vec<u64>> = (0..n).map(|_| Vec::with_capacity(degree)).collect();
    let mut perm: Vec<u64> = (0..n as u64).collect();
    for _ in 0..degree {
        for i in (1..n).rev() {
            let j = rng.random_range(0..i);
            perm.swap(i, j);
        }
        for (u, &v) in perm.iter().enumerate() {
            graph[u].push(v);
        }
    }
    graph
}

pub enum Bytes {
    Mem(AlignedVec),
    Mmap(memmap2::Mmap),
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Bytes::Mem(v) => v.as_slice(),
            Bytes::Mmap(m) => m,
        }
    }
}

pub fn read_rkyv(path: &Path, mmap: bool) -> Result<Bytes> {
    let file = File::open(path)?;
    if mmap {
        // SAFETY: the file is not modified while mapped.
        Ok(Bytes::Mmap(unsafe { memmap2::Mmap::map(&file)? }))
    } else {
        let len = file.metadata()?.len() as usize;
        let mut buf = AlignedVec::<16>::with_capacity(len);
        // SAFETY: `AlignedVec` guarantees `len` bytes of capacity.
        unsafe { buf.set_len(len) };
        std::io::BufReader::new(file).read_exact(buf.as_mut_slice())?;
        Ok(Bytes::Mem(buf))
    }
}

/// Serializes `graph` with both libraries into `dir` and loads the results
/// back, in memory or memory-mapped.
pub struct Fixture {
    pub graph: Vec<Vec<u64>>,
    eps: MemCase<Vec<Vec<u64>>>,
    rkyv_bytes: Bytes,
}

impl Fixture {
    pub fn new(graph: Vec<Vec<u64>>, dir: &Path, mmap: bool) -> Result<Self> {
        let eps_path = dir.join("graph.epserde");
        // SAFETY: serialization of a plain `Vec<Vec<u64>>`.
        unsafe { graph.store(&eps_path)? };
        let rkyv_path = dir.join("graph.rkyv");
        let bytes = rkyv::to_bytes::<RkyvError>(&graph).context("rkyv serialization")?;
        File::create(&rkyv_path)?.write_all(&bytes)?;
        drop(bytes);
        // SAFETY: the file was just written by ε-serde from a `Vec<Vec<u64>>`.
        let eps = unsafe {
            if mmap {
                <Vec<Vec<u64>>>::mmap(&eps_path, Flags::empty())?
            } else {
                <Vec<Vec<u64>>>::load_mem(&eps_path)?
            }
        };
        let rkyv_bytes = read_rkyv(&rkyv_path, mmap)?;
        let this = Self {
            graph,
            eps,
            rkyv_bytes,
        };
        // Sanity check: identical graphs.
        let n = this.graph.len();
        assert_eq!(this.eps().num_nodes(), n);
        assert_eq!(this.rkyv().num_nodes(), n);
        for u in 0..n {
            assert_eq!(this.eps().successors(u), this.graph.successors(u));
            assert_eq!(this.rkyv().successors(u), this.graph.successors(u));
        }
        Ok(this)
    }

    /// ε-serde's ε-copy deserialized graph.
    pub fn eps(&self) -> &Vec<&[u64]> {
        self.eps.uncase()
    }

    /// rkyv's archived graph (accessed without validation).
    pub fn rkyv(&self) -> &ArchivedVec<ArchivedVec<u64>> {
        // SAFETY: the bytes were written by rkyv from a `Vec<Vec<u64>>`.
        unsafe { rkyv::access_unchecked(self.rkyv_bytes.as_ref()) }
    }
}
