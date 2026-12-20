//! A name from a program's source as a person reads it. The functions
//! live in `corvid_ir::readable_label`, where the code that writes a
//! refusal's entry can call them too; they are named here as before.

pub use corvid_ir::readable_label::{label_of_path, readable_label};
