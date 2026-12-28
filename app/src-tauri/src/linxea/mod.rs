//! Linxea, read from the « Relevé de Situation » its clients download (PLAN-15, `docs/linxea.md`).
//! Nothing here calls Linxea. `read` is pure: bytes in, the statement of the contract out.

pub mod import;
mod pdf;
mod statement;

pub use statement::{read, Read};
