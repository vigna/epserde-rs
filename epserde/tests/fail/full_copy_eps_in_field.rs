/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// A full_copy(...)-pinned parameter F shares a field with an ε-copy parameter
// E, and the field type (ControlFlow) ε-copy deserializes F. The type of
// the field in the DeserType keeps F verbatim, so it is not the field's real
// deserialization type. The FullCopyConsistent assertion surfaces an
// actionable diagnostic instead of a raw type mismatch.

use epserde::prelude::*;

// The field type is written with a qualified path on purpose: the diagnostic
// must point at the constructor ControlFlow, not the leading std qualifier.
#[derive(Epserde)]
#[epserde(full_copy(F))]
struct S<F, E>(std::ops::ControlFlow<F, E>);

fn main() {}
