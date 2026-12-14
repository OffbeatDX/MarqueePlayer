//! Single integration test binary for `library` (avoids linking 8 separate test binaries).
#![allow(clippy::duplicate_mod)]

#[path = "integration/details.rs"]
mod details;
#[path = "integration/edit.rs"]
mod edit;
#[path = "integration/formats.rs"]
mod formats;
#[path = "integration/fuzz.rs"]
mod fuzz;
#[path = "integration/meta.rs"]
mod meta;
#[path = "integration/paths.rs"]
mod paths;
#[path = "integration/progressive.rs"]
mod progressive;
#[path = "integration/remote.rs"]
mod remote;
