//! Run the release's licence collector for a native build, without the AppImage's
//! bundled libraries and fonts. The PKGBUILD installs this as an xtask example.

// Only the notice collector and the command helpers it calls are needed here.
#![allow(dead_code)]

#[path = "../src/cmd.rs"]
mod cmd;
#[path = "../src/release/notices.rs"]
mod notices;
#[path = "../src/report.rs"]
mod report;

use std::path::Path;

fn main() -> Result<(), report::Fail> {
    let version = std::env::var("MP_RELEASE_VERSION").expect("release number");
    let n = notices::generate(Path::new("."), "x86_64-unknown-linux-gnu", &version, Path::new("target/release"), &[])?;
    if !n.missing.is_empty() {
        return Err(report::Fail::msg(format!("Missing licences: {:?}", n.missing)));
    }
    print!("{}", n.text);
    Ok(())
}
