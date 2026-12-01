// The window's markup lives with the app (crates/app/ui); it is compiled here.
//
// `@platform` is the folder of what only one system's window has, chosen by the system built
// for: `ui/platform/macos` (the menu bar, `MacMenu`) or `ui/platform/other` (nothing: the window
// as it was). app.slint's `AppWindow` inherits `PlatformWindow` from it, and re-exports its
// globals.
//
// The translations (translations/, docs/translating.md) are bundled into the exe: every
// language's catalog, found by the `@tr(...)` messages' own text (no default context, so a
// message is one entry whatever component it is in, shared with the Rust code's `tr!`). With
// the `pseudo` feature (the app's bench builds) a pseudo-locale is bundled too, written here
// from the template.

#[path = "../i18n/src/po.rs"]
#[allow(dead_code)]
mod po;
#[path = "../i18n/src/pseudo.rs"]
mod pseudo;

use std::path::{Path, PathBuf};

fn main() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/ui");
    let platform = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") { "macos" } else { "other" };
    let paths = std::collections::HashMap::from([("platform".to_owned(), ui.join("platform").join(platform))]);
    let translations = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../translations");
    println!("cargo:rerun-if-changed={}", translations.display());
    let pot = translations.join("marquee-ui.pot");
    if pot.is_file() {
        println!("cargo:rerun-if-changed={}", pot.display());
    }
    for d in std::fs::read_dir(&translations).expect("translations/").filter_map(Result::ok) {
        let po = d.path().join("LC_MESSAGES").join("marquee-ui.po");
        if po.is_file() {
            println!("cargo:rerun-if-changed={}", po.display());
        }
    }
    let bundle = if std::env::var_os("CARGO_FEATURE_PSEUDO").is_some() { with_pseudo(&translations) } else { translations };
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .with_library_paths(paths)
        .with_bundled_translations(bundle)
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("../app/ui/app.slint", config).expect("Slint build failed");
}

/// The catalogs copied to OUT_DIR, with the pseudo-locale's beside them (`pseudo/`).
fn with_pseudo(translations: &Path) -> PathBuf {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("translations");
    let _ = std::fs::remove_dir_all(&out);
    for d in std::fs::read_dir(translations).expect("translations/").filter_map(Result::ok) {
        let po = d.path().join("LC_MESSAGES").join("marquee-ui.po");
        if po.is_file() {
            let dest = out.join(d.file_name()).join("LC_MESSAGES");
            std::fs::create_dir_all(&dest).unwrap();
            std::fs::copy(&po, dest.join("marquee-ui.po")).unwrap();
        }
    }
    let template = std::fs::read_to_string(translations.join("marquee-ui.pot")).expect("translations/marquee-ui.pot");
    let mut catalog = po::parse(&template).unwrap_or_else(|e| panic!("translations/marquee-ui.pot: {e}"));
    catalog.header = vec![
        ("Language".into(), "pseudo".into()),
        ("Content-Type".into(), "text/plain; charset=UTF-8".into()),
        ("Plural-Forms".into(), "nplurals=2; plural=(n != 1);".into()),
    ];
    for e in &mut catalog.entries {
        e.text = if e.plural.is_empty() { vec![pseudo::transform(&e.id)] } else { vec![pseudo::transform(&e.id), pseudo::transform(&e.plural)] };
    }
    let dest = out.join("pseudo").join("LC_MESSAGES");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("marquee-ui.po"), po::write(&catalog)).unwrap();
    out
}
