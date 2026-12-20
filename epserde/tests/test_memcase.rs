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
        unsafe { person.store_unchecked(&path)? };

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
    unsafe { data.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { TestData::read_mem_unchecked(cursor, buffer.len())? };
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
    unsafe { data.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mmap_case = unsafe { TestData::read_mmap_unchecked(cursor, buffer.len(), Flags::empty())? };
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
    unsafe { u64::MAX.serialize_unchecked(&mut buffer)? };
    for len in buffer.len() - 8..buffer.len() {
        let prefix = &buffer[..len];
        assert!(unsafe { u64::read_mem_unchecked(prefix, len) }.is_err());
        #[cfg(feature = "mmap")]
        assert!(unsafe { u64::read_mmap_unchecked(prefix, len, Flags::empty()) }.is_err());
    }
    Ok(())
}

#[test]
fn test_into_iter() -> anyhow::Result<()> {
    let data = vec![10, 20, 30, 40, 50];

    let mut buffer = Vec::new();
    unsafe { data.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case = unsafe { Vec::<i32>::read_mem_unchecked(cursor, buffer.len())? };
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
    unsafe { data.serialize_unchecked(&mut buffer)? };
    let cursor = <AlignedCursor>::from_slice(&buffer);
    let mem_case: MemCase<Vec<i32>> =
        unsafe { Vec::<i32>::read_mem_unchecked(cursor, buffer.len())? };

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

/// Unchecked methods read all data with a single call, as documented.
#[cfg(feature = "std")]
#[test]
fn test_unchecked_single_read() -> anyhow::Result<()> {
    // Longer than the chunks read by read_mem_checked
    let data = vec![1_u64; 300_000];
    let mut bytes = Vec::new();
    // SAFETY: Vec<u64> has no padding
    unsafe { data.serialize_unchecked(&mut bytes)? };

    let mut lens = vec![];
    let reader = Recorder {
        data: &bytes,
        lens: &mut lens,
    };
    // SAFETY: the data comes from a serialization, and the reader does not
    // read the buffer it receives
    let case = unsafe { <Vec<u64>>::read_mem_unchecked(reader, bytes.len())? };
    assert_eq!(**case.uncase(), data);
    assert_eq!(lens, [bytes.len()]);

    #[cfg(feature = "mmap")]
    {
        let mut lens = vec![];
        let reader = Recorder {
            data: &bytes,
            lens: &mut lens,
        };
        // SAFETY: as above
        let case = unsafe { <Vec<u64>>::read_mmap_unchecked(reader, bytes.len(), Flags::empty())? };
        assert_eq!(**case.uncase(), data);
        assert_eq!(lens, [bytes.len()]);
    }
    Ok(())
}

/// Of the safe methods, read_mem_checked reads the data in chunks of 1 MiB, and
/// read_mmap_checked with a single call, as documented.
#[cfg(all(feature = "checked", feature = "std"))]
#[test]
fn test_checked_reads() -> anyhow::Result<()> {
    const MIB: usize = 1 << 20;
    let data = vec![1_u64; 300_000];
    let mut bytes = Vec::new();
    data.serialize_checked(&mut bytes)?;

    let mut lens = vec![];
    let reader = Recorder {
        data: &bytes,
        lens: &mut lens,
    };
    let case = <Vec<u64>>::read_mem_checked(reader, bytes.len())?;
    assert_eq!(**case.uncase(), data);
    assert_eq!(lens, [MIB, MIB, bytes.len() - 2 * MIB]);

    #[cfg(feature = "mmap")]
    {
        let mut lens = vec![];
        let reader = Recorder {
            data: &bytes,
            lens: &mut lens,
        };
        let case = <Vec<u64>>::read_mmap_checked(reader, bytes.len(), Flags::empty())?;
        assert_eq!(**case.uncase(), data);
        assert_eq!(lens, [bytes.len()]);
    }
    Ok(())
}
