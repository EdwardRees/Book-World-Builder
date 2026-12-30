//! Moving a world, a series or one book between computers as a single `.inkally-world` file (see
//! docs/superpowers/specs/2026-12-29-board-pin-layering-and-world-transfer-design.md). Everything here works on bytes,
//! so the desktop commands (paths) and the web commands (picked files) share one implementation.

pub mod apply;
pub mod collect;
pub mod file;
pub mod preview;
pub mod scope;

#[cfg(test)]
mod tests;
