//! Linxea, read from the Excel file its clients export (PLAN-14, `docs/linxea.md`). Nothing here
//! calls Linxea. `read` is pure: bytes in, the statements of the contracts out.

pub mod import;
mod statement;

pub use statement::{read, Read};
