//! The package's tests, one module per file, linked into one test binary (`autotests =
//! false` in Cargo.toml): one link and one binary on disk instead of one per file (edom
//! decision 0153). Run one file's tests with a filter on its module: `cargo nextest run
//! log::`.

mod latex;
mod log;
mod master;
