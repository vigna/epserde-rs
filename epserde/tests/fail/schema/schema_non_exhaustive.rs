// Instances of Schema and SchemaRow cannot be created outside of the crate, so
// new fields can be added.

use epserde::ser::{Schema, SchemaRow};

fn main() {
    let _ = Schema(Vec::new());
    let _ = SchemaRow {
        field: String::new(),
        ty: String::new(),
        offset: 0,
        size: 0,
        align: 0,
    };
}
