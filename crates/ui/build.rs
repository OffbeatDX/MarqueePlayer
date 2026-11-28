// The window's markup lives with the app (crates/app/ui); it is compiled here.
//
// `@platform` is the folder of what only one system's window has, chosen by the system built
// for: `ui/platform/macos` (the menu bar, `MacMenu`) or `ui/platform/other` (nothing: the window
// as it was). app.slint's `AppWindow` inherits `PlatformWindow` from it, and re-exports its
// globals.
fn main() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/ui");
    let platform = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") { "macos" } else { "other" };
    let paths = std::collections::HashMap::from([("platform".to_owned(), ui.join("platform").join(platform))]);
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()).with_library_paths(paths);
    slint_build::compile_with_config("../app/ui/app.slint", config).expect("Slint build failed");
}
