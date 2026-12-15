/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits and implementations to write named fields during serialization.
//!
//! [`SerInner::_ser_inner`] writes on a [`WriteWithNames`], rather
//! than on a [`WriteWithPos`], with the purpose of easily recording write
//! events happening during a serialization.

use super::*;

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Trait extending [`WriteWithPos`] with methods providing alignment,
/// serialization of named data, and writing of byte slices of zero-copy types.
///
/// The purpose of this trait is that of interposing between [`SerInner`] and
/// the underlying [`WriteWithPos`] a layer in which serialization operations
/// can be easily intercepted and recorded. In particular, serialization methods
/// must use the methods of this trait if they want to record the schema of the
/// serialized data; this is true (maybe counterintuitively) even of ancillary
/// data such as tags and slice lengths: see [`helpers`] or the [implementation
/// of `Option`] for examples. All methods have a default implementation; other
/// implementations must write exactly the same bytes as the default
/// implementations.
///
/// There are two implementations of [`WriteWithNames`]: [`WriterWithPos`],
/// which uses the default implementation, and [`SchemaWriter`], which
/// additionally records a [`Schema`] of the serialized data.
///
/// [implementation of `Option`]: impls::prim
pub trait WriteWithNames: WriteWithPos + Sized {
    /// Adds zero padding so that `self.pos()` becomes a multiple of
    /// `V::pad_to()` (a value of zero requests no alignment).
    ///
    /// Other implementations must write the same number of zeros.
    fn align<V: PadTo>(&mut self) -> Result<()> {
        const ZEROS: [u8; 64] = [0; 64];
        let mut padding = pad_align_to(self.pos(), V::pad_to());
        while padding > 0 {
            let chunk = padding.min(ZEROS.len());
            self.write_all(&ZEROS[..chunk])?;
            padding -= chunk;
        }
        Ok(())
    }

    /// Writes a value with an associated name.
    ///
    /// The default implementation simply delegates to [`SerInner::_ser_inner`].
    /// Other implementations might use the name information (e.g.,
    /// [`SchemaWriter`]), but they must in the end delegate to
    /// [`SerInner::_ser_inner`].
    ///
    /// # Safety
    ///
    /// See the documentation of [`Serialize`].
    ///
    /// [`Serialize`]: super::Serialize
    unsafe fn write<V: SerInner>(&mut self, _field_name: &str, value: &V) -> Result<()> {
        unsafe { value._ser_inner(self) }
    }

    /// Writes the memory representation of a (slice of a) zero-copy type.
    ///
    /// This method is used by [`write_values`], which takes care of padding
    /// bytes: hand-written serialization code should call [`write_values`], as
    /// a slice of bytes cannot contain padding bytes, which are uninitialized.
    ///
    /// The default implementation simply delegates to
    /// [`WriteNoStd::write_all`]. Other implementations might use the type
    /// information in `V` (e.g., [`SchemaWriter`]), but they must in the end
    /// delegate to [`WriteNoStd::write_all`].
    ///
    /// [`write_values`]: WriteWithNames::write_values
    fn write_bytes<V: ZeroCopy>(&mut self, value: &[u8]) -> Result<()> {
        self.write_all(value)
    }

    /// Writes the memory representation of a slice of values of a zero-copy
    /// type, replacing padding bytes with zeros.
    ///
    /// The default implementation calls [`write_bytes`] once, if the type has no
    /// padding (see [`CopyType::NO_PADDING`]); otherwise, it copies the values
    /// to a buffer, and calls [`write_bytes`] on consecutive pieces of their
    /// memory representation, which might end inside a value.
    ///
    /// # Panics
    ///
    /// Panics if the type is declared as zero-copy, but it is not (see
    /// [`check_zero_copy`]).
    ///
    /// [`write_bytes`]: WriteWithNames::write_bytes
    /// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
    /// [`check_zero_copy`]: helpers::check_zero_copy
    fn write_values<V: ZeroCopy>(&mut self, values: &[V]) -> Result<()> {
        helpers::check_zero_copy::<V>();
        if V::NO_PADDING {
            self.write_bytes::<V>(helpers::bytes_of(values))
        } else {
            helpers::write_clearing_padding(values, self.pos(), |bytes| {
                self.write_bytes::<V>(bytes)
            })
        }
    }
}

impl<F: WriteNoStd> WriteWithNames for WriterWithPos<'_, F> {}

/// Information about data written during serialization, either fields or
/// ancillary data such as option tags and slice lengths.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
pub struct SchemaRow {
    /// Name of the piece of data.
    pub field: String,
    /// Type of the piece of data.
    pub ty: String,
    /// Offset from the start of the file.
    pub offset: usize,
    /// Length in bytes of the piece of data.
    pub size: usize,
    /// The alignment needed by the piece of data, zero if not applicable
    /// (e.g., primitive fields, ancillary data, or structures).
    pub align: usize,
}

#[derive(Default, Debug, Clone)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
/// A vector containing all the fields written during serialization, including
/// ancillary data such as slice lengths and [`Option`] tags.
pub struct Schema(pub Vec<SchemaRow>);

impl Schema {
    /// Returns a CSV representation of the schema, including the serialized
    /// data bytes (see also [`to_csv`], which excludes them).
    ///
    /// WARNING: the size of the CSV will be larger than the size of the
    /// serialized file, so it is not a good idea to call this method
    /// on big structures.
    ///
    /// # Panics
    ///
    /// Panics if `data` is shorter than the extent of the schema (i.e., if it
    /// is not the buffer the schema was recorded from).
    ///
    /// [`to_csv`]: Self::to_csv
    pub fn to_csv_with_data(&self, data: &[u8]) -> String {
        let mut result = "field,offset,align,size,ty,bytes\n".to_string();
        for i in 0..self.0.len().saturating_sub(1) {
            let row = &self.0[i];
            // The bytes of a composed type are not printed
            if row.offset == self.0[i + 1].offset {
                result.push_str(&format!(
                    "{},{},{},{},{},\n",
                    row.field,
                    row.offset,
                    row.align,
                    row.size,
                    csv_quote(&row.ty),
                ));
            } else {
                result.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    row.field,
                    row.offset,
                    row.align,
                    row.size,
                    csv_quote(&row.ty),
                    csv_quote(&format!(
                        "{:02x?}",
                        &data[row.offset..row.offset + row.size]
                    )),
                ));
            }
        }

        // The last row cannot be that of a composed type, as it would be
        // followed by those of its components
        if let Some(row) = self.0.last() {
            result.push_str(&format!(
                "{},{},{},{},{},{}\n",
                row.field,
                row.offset,
                row.align,
                row.size,
                csv_quote(&row.ty),
                csv_quote(&format!(
                    "{:02x?}",
                    &data[row.offset..row.offset + row.size]
                )),
            ));
        }

        result
    }

    /// Return a CSV representation of the schema, excluding data.
    pub fn to_csv(&self) -> String {
        let mut result = "field,offset,align,size,ty\n".to_string();
        for row in &self.0 {
            result.push_str(&format!(
                "{},{},{},{},{}\n",
                row.field,
                row.offset,
                row.align,
                row.size,
                csv_quote(&row.ty)
            ));
        }
        result
    }
}

/// Quotes a CSV field if necessary: type names such as Vec<(u32, u16)> contain
/// commas that would otherwise shift the columns.
fn csv_quote(field: &str) -> String {
    if field.contains(',') || field.contains('"') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// A [`WriteWithNames`] that keeps track of the data written on an underlying
/// [`WriteWithPos`] in a [`Schema`].
#[derive(Debug)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
pub struct SchemaWriter<'a, W> {
    /// What we actually write on.
    writer: &'a mut W,
    /// The schema so far.
    pub schema: Schema,
    /// A recursively-built sequence of previous names.
    path: Vec<String>,
}

impl<'a, W: WriteWithPos> SchemaWriter<'a, W> {
    /// Create a new empty [`SchemaWriter`] on top of a generic writer `W`.
    pub fn new(backend: &'a mut W) -> Self {
        Self {
            writer: backend,
            schema: Default::default(),
            path: Vec::new(),
        }
    }

    /// Adds to the schema a row for the memory representation, of the given
    /// size in bytes, of a (slice of a) zero-copy type.
    fn push_zero<V: ZeroCopy>(&mut self, size: usize) {
        self.path.push("zero".to_string());
        // Note that we are writing the schema row of the field before
        // having written its content.
        self.schema.0.push(SchemaRow {
            field: self.path.join("."),
            ty: core::any::type_name::<V>().to_string(),
            offset: self.pos(),
            size,
            align: V::pad_to(),
        });
        self.path.pop();
    }
}

impl<W: WriteNoStd> WriteNoStd for SchemaWriter<'_, W> {
    fn write_all(&mut self, buf: &[u8]) -> ser::Result<()> {
        self.writer.write_all(buf)
    }

    fn flush(&mut self) -> ser::Result<()> {
        self.writer.flush()
    }
}

impl<W: WriteWithPos> WriteWithPos for SchemaWriter<'_, W> {
    fn pos(&self) -> usize {
        self.writer.pos()
    }
}

/// WARNING: these implementations must be kept in sync with the ones
/// in the default implementation of [`WriteWithNames`].
impl<W: WriteWithPos> WriteWithNames for SchemaWriter<'_, W> {
    fn align<V: PadTo>(&mut self) -> Result<()> {
        const ZEROS: [u8; 64] = [0; 64];
        let padding = pad_align_to(self.pos(), V::pad_to());
        if padding != 0 {
            self.schema.0.push(SchemaRow {
                field: "PADDING".into(),
                ty: format!("[u8; {}]", padding),
                offset: self.pos(),
                size: padding,
                align: 1,
            });
            let mut rem = padding;
            while rem > 0 {
                let chunk = rem.min(ZEROS.len());
                self.write_all(&ZEROS[..chunk])?;
                rem -= chunk;
            }
        }

        Ok(())
    }

    unsafe fn write<V: SerInner>(&mut self, field_name: &str, value: &V) -> Result<()> {
        // Prepare a row with the field name and the type
        self.path.push(field_name.into());
        let pos = self.pos();

        let len = self.schema.0.len();
        unsafe { value._ser_inner(self)? };

        // This is slightly inefficient because we have to shift
        // the whole vector, but it's not a big deal and it keeps
        // the schema in the correct order.
        self.schema.0.insert(
            len,
            SchemaRow {
                field: self.path.join("."),
                ty: core::any::type_name::<V>().to_string(),
                offset: pos,
                align: 0,
                size: self.pos() - pos,
            },
        );
        self.path.pop();
        Ok(())
    }

    fn write_bytes<V: ZeroCopy>(&mut self, value: &[u8]) -> Result<()> {
        self.push_zero::<V>(value.len());
        self.write_all(value)
    }

    fn write_values<V: ZeroCopy>(&mut self, values: &[V]) -> Result<()> {
        helpers::check_zero_copy::<V>();
        // A single row, also if the values are written in pieces
        self.push_zero::<V>(core::mem::size_of_val(values));
        if V::NO_PADDING {
            self.write_all(helpers::bytes_of(values))
        } else {
            helpers::write_clearing_padding(values, self.pos(), |bytes| self.write_all(bytes))
        }
    }
}
