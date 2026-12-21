//! XTB, read from the Excel file the user exports (PLAN-11, `docs/xtb.md`). Nothing here calls
//! XTB. `read` is pure: bytes in, a `Statement` out. `matching` finds the ISIN of its titles.

pub mod import;
pub mod matching;
mod sources;
mod statement;
mod workbook;

pub use sources::Online;
pub use statement::{read, SetAside, Statement};

/// The source its failures are written under.
pub const SOURCE: &str = "XTB";
