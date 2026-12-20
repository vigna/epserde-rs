/*
 * SPDX-FileCopyrightText: 2023 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::iter::zip;
use epserde::{deser::Owned, prelude::*};

#[derive(Epserde, Debug, PartialEq, Eq, Default, Clone)]
struct PersonVec<A, B> {
    a: A,
    b: B,
    test: isize,
}

impl<A, B> PersonVec<A, B> {
    #[cfg_attr(not(feature = "mmap"), allow(dead_code))]
    pub fn get_test(&self) -> isize {
        self.test
    }
}

#[cfg(feature = "mmap")]
#[derive(Epserde, Debug, PartialEq, Eq, Default, Clone)]
struct Data<A> {
    a: A,
    b: Vec<i32>,
}

#[cfg(feature = "mmap")]
#[test]
fn test_mem_case() -> anyhow::Result<()> {
    type Person = PersonVec<Vec<usize>, Data<Vec<u16>>>;

    // Create a new value to serialize
    let person = Person {
        a: vec![0x89; 6],
        b: Data {
            a: vec![0x42; 7],
            b: vec![0xbadf00d; 2],
        },
        test: -0xbadf00d,
    };
    // Serialize to a unique file in the system temporary directory
    let path = std::env::temp_dir().join(format!("epserde-test-memcase-{}", std::process::id()));
    let result = (|| -> anyhow::Result<()> {
        person.store(&path)?;

        let res = unsafe { Person::load_mem_unchecked(&path)? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::load_mmap_unchecked(&path, Flags::empty())? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::load_mem_unchecked(&path)? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::load_full_unchecked(&path)? };
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::mmap_unchecked(&path, Flags::empty())? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::mmap_unchecked(&path, Flags::TRANSPARENT_HUGE_PAGES)? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);

        let res = unsafe { Person::mmap_unchecked(&path, Flags::empty())? };
        let res = res.uncase();
        assert_eq!(res.test, person.test);
        assert_eq!(res.get_test(), person.test);
        assert_eq!(res.a, person.a);
        assert_eq!(res.b.a, person.b.a);
        assert_eq!(res.b.b, person.b.b);
        Ok(())
    })();

    // Clean up the file, even if a check failed
    let removed = std::fs::remove_file(&path);
    result?;
    removed?;
    Ok(())
}

#[derive(Epserde, Debug, PartialEq, Eq, Default, Clone)]
struct TestData {
    values: Vec<i32>,
    count: usize,
}

#[test]
fn test_read_mem() -> anyhow::Result<()> {
    let data = TestData {
        values: vec![1, 2, 3, 4, 5],
        count: 42,
    };

    let mut buffer = Vec::new();
    data.serialize(&mut buffer)?;
    let mut cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { TestData::read_mem_unchecked(&mut cursor, buffer.len())? };
    let deserialized = mem_case.uncase();

    assert_eq!(deserialized.values, data.values);
    assert_eq!(deserialized.count, data.count);
    Ok(())
}

#[cfg(feature = "mmap")]
#[test]
fn test_read_mmap() -> anyhow::Result<()> {
    // Create test data

    let data = TestData {
        values: vec![10, 20, 30, 40, 50],
        count: 123,
    };

    let mut buffer = Vec::new();
    data.serialize(&mut buffer)?;
    let mut cursor = <AlignedCursor>::from_slice(&buffer);
    let mmap_case =
        unsafe { TestData::read_mmap_unchecked(&mut cursor, buffer.len(), Flags::empty())? };
    let deserialized = mmap_case.uncase();

    assert_eq!(deserialized.values, data.values);
    assert_eq!(deserialized.count, data.count);
    Ok(())
}

// The memory allocated by the loading methods is longer than the data, but the
// excess bytes must not be read as part of the data
#[test]
fn test_truncated() -> anyhow::Result<()> {
    let mut buffer = Vec::new();
    u64::MAX.serialize(&mut buffer)?;
    for len in buffer.len() - 8..buffer.len() {
        let prefix = &buffer[..len];
        assert!(unsafe { u64::read_mem_unchecked(&mut &prefix[..], len) }.is_err());
        #[cfg(feature = "mmap")]
        assert!(
            unsafe { u64::read_mmap_unchecked(&mut &prefix[..], len, Flags::empty()) }.is_err()
        );
    }
    Ok(())
}

#[test]
fn test_into_iter() -> anyhow::Result<()> {
    let data = vec![10, 20, 30, 40, 50];

    let mut buffer = Vec::new();
    data.serialize(&mut buffer)?;
    let mut cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { Vec::<i32>::read_mem_unchecked(&mut cursor, buffer.len())? };
    let deserialized = *mem_case.uncase();

    zip(data.iter(), deserialized).for_each(|(v, w)| {
        assert_eq!(w, v);
    });
    Ok(())
}

#[test]
fn test_deref() -> anyhow::Result<()> {
    let data = vec![100, 200, 300, 400, 500];

    let mut buffer = Vec::new();
    data.serialize(&mut buffer)?;
    let mut cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case: MemCase<Vec<i32>> =
        unsafe { Vec::<i32>::read_mem_unchecked(&mut cursor, buffer.len())? };

    assert_eq!(&*mem_case, &data[..]);
    for (d, m) in data.iter().zip(mem_case.iter()) {
        assert_eq!(m, d);
    }

    let mem_case: MemCase<Owned<Vec<i32>>> = data.clone().into();

    assert_eq!(&*mem_case, &data[..]);
    for (d, m) in data.iter().zip(mem_case.iter()) {
        assert_eq!(m, d);
    }

    let _uncase: &Vec<i32> = mem_case.uncase();
    Ok(())
}

#[test]
fn test_owned_has_only_a_deser_type() -> anyhow::Result<()> {
    fn has_deser_type<T: Deser>() {}
    has_deser_type::<Owned<Vec<u64>>>();
    let case: MemCase<Owned<Vec<u64>>> = vec![1_u64, 2].into();
    assert_eq!(case.uncase(), &vec![1_u64, 2]);
    Ok(())
}

// The size of a MemCase is that of the structure, plus what is owned by the
// instance and by the backend
#[cfg(feature = "mem_dbg")]
#[test]
fn test_mem_size() -> anyhow::Result<()> {
    use mem_dbg::{DbgFlags, MemDbg, MemSize, SizeFlags};

    #[derive(Epserde, MemSize, MemDbg)]
    struct Pair<A> {
        a: A,
        v: Vec<u16>,
    }

    let mut data = Vec::new();
    let len = Pair {
        a: vec![1_u64; 1000],
        v: vec![2; 9],
    }
    .serialize(&mut data)?;
    let case = <Pair<Vec<u64>>>::read_mem(&mut data.as_slice(), len)?;

    let flags = SizeFlags::default();
    let instance = case.uncase();
    assert_eq!(instance.a.len(), 1000);
    assert_eq!(instance.v.len(), 9);
    // The data of a is owned by the backend, that of v by the instance
    let owned_by_instance = instance.mem_size(flags) - size_of_val(instance);
    assert_eq!(owned_by_instance, 18);
    // The memory has exactly the length of the data, which is not a multiple of
    // the alignment
    assert_ne!(len % 8, 0);
    let size = case.mem_size(flags);
    assert_eq!(size, size_of_val(&case) + owned_by_instance + len);

    let mut out = String::new();
    case.mem_dbg_on(&mut out, DbgFlags::default())?;
    assert!(out.contains("Pair<&[u64]>") && out.contains("MemBackend"));
    Ok(())
}

/// A reader recording the length of the buffers passed to `read_exact`.
#[cfg(feature = "std")]
struct Recorder<'a> {
    data: &'a [u8],
    lens: &'a mut Vec<usize>,
}

#[cfg(feature = "std")]
impl std::io::Read for Recorder<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.data.read(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> std::io::Result<()> {
        self.lens.push(buf.len());
        self.data.read_exact(buf)
    }
}

// Miri takes minutes on the larger length
#[cfg(feature = "std")]
const SINGLE_READ_LEN: usize = if cfg!(miri) { 300 } else { 300_000 };

/// Unchecked methods read all data with a single call, as documented.
#[cfg(feature = "std")]
#[test]
fn test_unchecked_single_read() -> anyhow::Result<()> {
    let data = vec![1_u64; SINGLE_READ_LEN];
    let mut bytes = Vec::new();
    data.serialize(&mut bytes)?;

    let mut lens = vec![];
    let mut reader = Recorder {
        data: &bytes,
        lens: &mut lens,
    };
    // SAFETY: the data comes from a serialization, and the reader does not
    // read the buffer it receives
    let case = unsafe { <Vec<u64>>::read_mem_unchecked(&mut reader, bytes.len())? };
    assert_eq!(**case.uncase(), data);
    assert_eq!(lens, [bytes.len()]);

    #[cfg(feature = "mmap")]
    {
        let mut lens = vec![];
        let mut reader = Recorder {
            data: &bytes,
            lens: &mut lens,
        };
        // SAFETY: as above
        let case =
            unsafe { <Vec<u64>>::read_mmap_unchecked(&mut reader, bytes.len(), Flags::empty())? };
        assert_eq!(**case.uncase(), data);
        assert_eq!(lens, [bytes.len()]);
    }
    Ok(())
}

/// The safe methods read all data with a single call, as documented.
#[cfg(feature = "std")]
#[test]
fn test_single_read() -> anyhow::Result<()> {
    let data = vec![1_u64; SINGLE_READ_LEN];
    let mut bytes = Vec::new();
    data.serialize(&mut bytes)?;

    let mut lens = vec![];
    let mut reader = Recorder {
        data: &bytes,
        lens: &mut lens,
    };
    let case = <Vec<u64>>::read_mem(&mut reader, bytes.len())?;
    assert_eq!(**case.uncase(), data);
    assert_eq!(lens, [bytes.len()]);

    #[cfg(feature = "mmap")]
    {
        let mut lens = vec![];
        let mut reader = Recorder {
            data: &bytes,
            lens: &mut lens,
        };
        let case = <Vec<u64>>::read_mmap(&mut reader, bytes.len(), Flags::empty())?;
        assert_eq!(**case.uncase(), data);
        assert_eq!(lens, [bytes.len()]);
    }
    Ok(())
}

// A MemCase can be sent to, or shared with, other threads if the deserialized
// instance can
#[test]
fn test_send_sync() {
    /// The inherent constants take precedence, if their bounds are satisfied,
    /// over those of the trait.
    struct Probe<T>(core::marker::PhantomData<T>);
    trait Fallback {
        const SEND: bool = false;
        const SYNC: bool = false;
    }
    impl<T> Fallback for Probe<T> {}
    impl<T: Send> Probe<T> {
        const SEND: bool = true;
    }
    impl<T: Sync> Probe<T> {
        const SYNC: bool = true;
    }

    type Loaded = Probe<MemCase<Vec<u64>>>;
    assert_eq!((Loaded::SEND, Loaded::SYNC), (true, true));
    type OwnedCell = Probe<epserde::deser::MemOwned<core::cell::Cell<u8>>>;
    assert_eq!((OwnedCell::SEND, OwnedCell::SYNC), (true, false));
    type OwnedRc = Probe<epserde::deser::MemOwned<std::rc::Rc<u8>>>;
    assert_eq!((OwnedRc::SEND, OwnedRc::SYNC), (false, false));
}
