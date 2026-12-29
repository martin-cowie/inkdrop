//! Printer discovery, the PDF-to-printer pipeline and printer status, shared by
//! the inkdrop desktop app and the `inkdrop-print` command-line tool.

pub mod describe;
pub mod discovery;
pub mod notifications;
pub mod pdf;
pub mod printing;
pub mod raster;
pub mod status;
pub mod view;

// Lets the shared test support module name this crate `inkdrop` in unit
// tests too, as the integration tests must.
#[cfg(test)]
extern crate self as inkdrop_core;

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod test_support;
