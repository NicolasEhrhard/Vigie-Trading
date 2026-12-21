//! XTB, read from the Excel file the user exports (PLAN-11, `docs/xtb.md`). Nothing here calls
//! the network, writes to the database or touches the file: bytes in, a `Statement` out.

mod statement;
mod workbook;

pub use statement::{read, SetAside, Statement};

/// The source its failures are written under.
pub const SOURCE: &str = "XTB";
