//! Stable IDs are independent of titles, translations, directory order and the
//! location of the config folder. Settings never supply paths.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use slint::{ModelRc, VecModel};

use super::*;
use crate::ThemeChoice;

// The filenames are stable too. In particular a translated name, an edit to
// [meta] or a user theme of the same name must not hide a bundled palette.
struct Bundle {
    id: &'static str,
    file: &'static str,
    source: &'static str,
}

const BUNDLED: &[Bundle] = &[
    Bundle { id: "default", file: "Default.toml", source: include_str!("bundled/default.toml") },
    Bundle { id: "apricot-dusk", file: "Apricot Dusk.toml", source: include_str!("bundled/apricot-dusk.toml") },
    Bundle { id: "catppuccin-mocha", file: "Catppuccin Mocha.toml", source: include_str!("bundled/catppuccin-mocha.toml") },
    Bundle { id: "tokyo-night", file: "Tokyo Night.toml", source: include_str!("bundled/tokyo-night.toml") },
    Bundle { id: "nord", file: "Nord.toml", source: include_str!("bundled/nord.toml") },
    Bundle { id: "rose-pine", file: "Rosé Pine.toml", source: include_str!("bundled/rose-pine.toml") },
    Bundle { id: "dracula", file: "Dracula.toml", source: include_str!("bundled/dracula.toml") },
    Bundle { id: "daylight", file: "Daylight.toml", source: include_str!("bundled/daylight.toml") },
];

/// Seed only at startup. Deleting a copy restores its original immediately,
/// without racing an editor's rename or writing in response to a watch event.
pub(super) fn install_bundles(paths: &Paths) {
    let dir = paths.bundled_themes();
    if let Err(e) = fs::create_dir_all(&dir) {
        log::warn!("creating {}: {e}", dir.display());
        return;
    }
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        log::warn!("expected a regular folder at {}", dir.display());
        return;
    }
    let files = BUNDLED.iter().map(|b| (b.file, b.source))
        .chain([("NOTICE.txt", include_str!("bundled/NOTICE.txt"))]);
    for (name, source) in files {
        let path = dir.join(name);
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(source.as_bytes()) {
                    log::warn!("writing {}: {e}", path.display());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => log::warn!("creating {}: {e}", path.display()),
        }
    }
}

impl Bundle {
    fn original(&self) -> Entry {
        Entry::new(self.id.into(), parse(self.source, true).expect("bundled theme parses"))
    }

    fn load(&self, dir: &Path) -> Result<Entry, String> {
        let path = dir.join(self.file);
        match path.symlink_metadata() {
            Ok(m) if m.is_file() => read_named(&path, self.id.into()),
            Ok(_) => Err("expected a regular file".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(self.original()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[derive(Default, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Metadata {
    name: String,
    author: String,
    description: String,
    version: String,
}

struct Entry {
    id: String,
    meta: Metadata,
    palette: Palette,
}

fn label(s: &str, limit: usize) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(limit).collect()
}

impl Entry {
    fn new(id: String, theme: ThemeFile) -> Self {
        let palette = theme.palette();
        Self { id, meta: theme.meta, palette }
    }

    fn choice(&self) -> ThemeChoice {
        let k = &self.palette.colors;
        let mut author = label(&self.meta.author, 60);
        let version = label(&self.meta.version, 24);
        if !version.is_empty() {
            if !author.is_empty() {
                author.push_str(" · ");
            }
            author.push_str(&version);
        }
        let mut description = label(&self.meta.description, 180);
        if let Some(bundle) = BUNDLED.iter().find(|b| b.id == self.id) {
            if !description.is_empty() {
                description.push('\n');
            }
            description.push_str("Bundled/");
            description.push_str(bundle.file);
        } else if let Some(file) = self.id.strip_prefix("file:") {
            if !description.is_empty() {
                description.push('\n');
            }
            description.push_str(&label(file, 255));
        }
        ThemeChoice {
            id: self.id.as_str().into(),
            name: match self.id.as_str() {
                "default" if self.meta.name == "Default" => tr!("Default").into(),
                "factory" => tr!("Factory default").into(),
                _ => self.meta.name.as_str().into(),
            },
            author: author.into(),
            description: description.into(),
            bg: k.bg.0,
            surface: k.surface.0,
            surface_hi: k.surface_hi.0,
            text: k.text.0,
            accent: k.accent.0,
            accent_text: k.accent_text.0,
        }
    }
}

fn read_named(path: &Path, id: String) -> Result<Entry, String> {
    // Limit both parsing and the potential error message from a stray large file.
    const MAX_BYTES: u64 = 256 * 1024;
    let mut text = String::new();
    fs::File::open(path).and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut text)).map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_BYTES || text.trim().is_empty() {
        return Err("empty or larger than 256 KiB".into());
    }
    let file = path.file_name().and_then(|f| f.to_str()).ok_or("non-UTF-8 filename")?;
    let mut theme = parse(&text, true)?;
    theme.meta.name = label(&theme.meta.name, 80);
    if theme.meta.name.is_empty() {
        theme.meta.name = label(path.file_stem().and_then(|s| s.to_str()).unwrap_or(file), 80);
    }
    Ok(Entry::new(id, theme))
}

pub(super) fn toml_path(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
}

fn discover(dir: &Path) -> io::Result<BTreeMap<String, Result<Entry, String>>> {
    let mut entries = BTreeMap::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let path = file.path();
        if !toml_path(&path) || !file.file_type()?.is_file() {
            continue;
        }
        let name = file.file_name().to_string_lossy().into_owned();
        let entry = read_named(&path, format!("file:{name}"));
        entries.insert(name, entry);
    }
    Ok(entries)
}

/// A snapshot of all sources, read on the watcher worker after a burst of saves.
pub(super) struct Scan {
    personal: Result<ThemeFile, String>,
    bundled: Vec<Result<Entry, String>>,
    files: io::Result<BTreeMap<String, Result<Entry, String>>>,
}

impl Scan {
    pub fn read(paths: &Paths) -> Self {
        let personal = match fs::read_to_string(paths.theme()) {
            Ok(text) if text.trim().is_empty() => Err("empty file".into()),
            Ok(text) => parse(&upgrade_text(&text).unwrap_or(text), false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(builtin()),
            Err(e) => Err(e.to_string()),
        };
        let dir = paths.bundled_themes();
        let bundled = if dir.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
            BUNDLED.iter().map(|b| Ok(b.original())).collect()
        } else {
            BUNDLED.iter().map(|b| b.load(&dir)).collect()
        };
        Self { personal, bundled, files: discover(&paths.themes()) }
    }
}

pub struct Catalog {
    pub(super) personal: ThemeFile,
    bundled: Vec<Entry>,
    installed: Vec<Entry>,
    errors: Vec<String>,
}

impl Catalog {
    pub(super) fn load(paths: &Paths) -> Self {
        let mut catalog = Self { personal: builtin(), bundled: Vec::new(), installed: Vec::new(), errors: Vec::new() };
        catalog.update(Scan::read(paths));
        catalog
    }

    /// Keep a bad save's last good values, but drop deleted files. A missing
    /// selection falls back without forgetting the ID (e.g. a drive returning).
    pub(super) fn update(&mut self, scan: Scan) -> bool {
        self.errors.clear();
        let mut changed = false;
        match scan.personal {
            Ok(theme) => {
                changed = theme != self.personal;
                self.personal = theme;
            }
            Err(e) => self.problem("theme.toml", &e),
        }
        let mut previous = std::mem::take(&mut self.bundled).into_iter();
        for (bundle, result) in BUNDLED.iter().zip(scan.bundled) {
            let last = previous.next();
            let entry = result.unwrap_or_else(|e| {
                self.problem(&format!("Bundled/{}", bundle.file), &e);
                last.unwrap_or_else(|| bundle.original())
            });
            self.bundled.push(entry);
        }
        // Keep Restore useful even after editing Default.toml. No reset writes
        // to disk, and an untouched installation has only one Default tile.
        static ORIGINAL: std::sync::LazyLock<Palette> = std::sync::LazyLock::new(|| builtin().palette());
        if self.bundled[0].palette != *ORIGINAL {
            self.bundled.push(Entry { id: "factory".into(), meta: Metadata::default(), palette: *ORIGINAL });
        }
        let mut old: BTreeMap<_, _> = self.installed.drain(..)
            .filter(|e| e.id != "legacy").map(|e| (e.id.clone(), e)).collect();
        if self.personal.palette() != *ORIGINAL || self.personal.accent.source == "fixed" {
            self.installed.push(Entry {
                id: "legacy".into(),
                meta: Metadata { name: "theme.toml".into(), ..Metadata::default() },
                palette: self.personal.palette(),
            });
        }
        let files = match scan.files {
            Ok(files) => files,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    self.problem("themes/", &e.to_string());
                    self.installed.extend(old.into_values());
                }
                return changed;
            }
        };
        for (file, result) in files {
            match result {
                Ok(entry) => self.installed.push(entry),
                Err(e) => {
                    self.problem(&file, &e);
                    if let Some(previous) = old.remove(&format!("file:{file}")) {
                        self.installed.push(previous);
                    }
                }
            }
        }
        changed
    }

    fn problem(&mut self, name: &str, error: &str) {
        log::warn!("theme {name:?}: {error}");
        self.errors.push(label(name, 255));
    }

    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.bundled.iter().chain(&self.installed)
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.entries().any(|e| e.id == id)
    }

    pub(super) fn original_id(&self) -> &'static str {
        if self.contains("factory") { "factory" } else { "default" }
    }

    fn selected(&self, settings: &Settings) -> (usize, &Entry) {
        let id = if settings.theme.is_empty() { "legacy" } else { &settings.theme };
        self.entries().enumerate().find(|(_, e)| e.id == id).unwrap_or((0, &self.bundled[0]))
    }

    pub fn publish(&self, app: &AppWindow, settings: &Settings) {
        let model = |list: &[Entry]| ModelRc::new(VecModel::from(list.iter().map(Entry::choice).collect::<Vec<_>>()));
        let g = app.global::<Appearance>();
        g.set_bundled(model(&self.bundled));
        g.set_installed(model(&self.installed));
        self.warning(app, settings);
    }

    fn warning(&self, app: &AppWindow, settings: &Settings) {
        let id = &settings.theme;
        let message = if !id.is_empty() && id != "legacy" && id != "factory" && !self.contains(id) {
            tr!("Theme unavailable. Using the default theme until {} returns.", label(id.strip_prefix("file:").unwrap_or(id), 255))
        } else if !self.errors.is_empty() {
            tr!("Could not load {}. Check the log for details.", self.errors.join(", "))
        } else {
            String::new()
        };
        app.global::<Appearance>().set_warning(message.into());
    }

    fn config(&self, settings: &Settings, palette: Palette) -> accent::Config {
        let k = palette.colors;
        accent::Config {
            follow_art: settings.follow_art.unwrap_or(self.personal.accent.source != "fixed"),
            fixed: (k.accent.rgb(), k.accent_text.rgb()),
            fallback: palette.fallback.rgb(),
            background: k.surface_hi.rgb(),
            transition: Duration::from_millis(self.personal.accent.transition_ms.min(60_000)),
        }
    }

    pub(super) fn activate(&self, app: &AppWindow, settings: &Settings, initial: bool) {
        let (index, entry) = self.selected(settings);
        let config = self.config(settings, entry.palette);
        let g = app.global::<Appearance>();
        g.set_selected(entry.id.as_str().into());
        g.set_selected_index(index as i32);
        g.set_follow_art(config.follow_art);
        self.warning(app, settings);
        entry.palette.apply(app);
        if initial {
            accent::install(app, config);
        } else {
            accent::set_config(config);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(Paths);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!("mp-themes-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&dir).unwrap();
            let paths = Paths::from_dirs(crate::edition::one_folder(&dir));
            fs::create_dir(paths.themes()).unwrap();
            Self(paths)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0.config);
        }
    }

    #[test]
    fn bundles_have_distinct_ids_and_legible_foregrounds() {
        let f = Fixture::new();
        let c = Catalog::load(&f.0);
        assert!(c.errors.is_empty());
        assert_eq!(c.bundled.len(), 8);
        assert_eq!(c.bundled[0].meta.name, "Default");
        assert_eq!(c.bundled[0].palette, builtin().palette());
        let mut ids = std::collections::BTreeSet::new();
        for entry in &c.bundled {
            assert!(ids.insert(&entry.id));
            let k = entry.palette.colors;
            let contrast = |a: Hex, b: Hex| library::accent::contrast(a.rgb(), b.rgb());
            for surface in [k.bg, k.surface, k.surface_hi] {
                for foreground in [k.text, k.text_dim, k.text_faint, k.accent] {
                    assert!(contrast(foreground, surface) >= 4.5, "{} {foreground:?} on {surface:?}", entry.id);
                }
            }
            assert!(contrast(k.accent, k.accent_text) >= 4.5);
        }
        let apricot = c.bundled[1].palette;
        assert_eq!(apricot.colors.accent.rgb(), [255, 183, 126]);
        assert_eq!(apricot.tint.0.as_argb_encoded(), 0xcb22213a);
    }

    #[test]
    fn bundled_files_are_editable_and_never_replace_a_user_theme() {
        let f = Fixture::new();
        let p = &f.0;
        let user = p.themes().join("Nord.toml");
        let other = "[colors]\nbg = '#121314'";
        fs::write(&user, other).unwrap();
        install_bundles(p);
        let dir = p.bundled_themes();
        assert!(dir.join("NOTICE.txt").is_file());
        for b in BUNDLED {
            assert_eq!(fs::read_to_string(dir.join(b.file)).unwrap(), b.source);
        }
        let mut c = Catalog::load(p);
        assert_eq!(c.bundled.len(), 8);
        assert_eq!(c.installed.len(), 1);
        let s = Settings { theme: "nord".into(), ..Settings::default() };
        let nord = dir.join("Nord.toml");
        let original = c.selected(&s).1.palette;
        let edited = "[meta]\nname = 'Winter'\n[colors]\nbg = '#010203'\n[motion]\npage = 9999";
        fs::write(&nord, edited).unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.selected(&s).1.meta.name, "Winter");
        assert_eq!(c.selected(&s).1.palette.colors.bg.rgb(), [1, 2, 3]);
        assert_eq!(c.personal.motion, builtin().motion);
        assert_eq!(c.installed[0].id, "file:Nord.toml");
        assert_eq!(c.installed[0].palette.colors.bg.rgb(), [18, 19, 20]);
        install_bundles(p);
        assert_eq!(fs::read_to_string(&user).unwrap(), other);
        assert_eq!(fs::read_to_string(&nord).unwrap(), edited);
        assert_eq!(Catalog::load(p).selected(&s).1.meta.name, "Winter");

        fs::write(&nord, "[broken").unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.errors, ["Bundled/Nord.toml"]);
        assert_eq!(c.selected(&s).1.meta.name, "Winter");
        install_bundles(p);
        assert_eq!(fs::read_to_string(&nord).unwrap(), "[broken");
        assert_eq!(Catalog::load(p).selected(&s).1.palette, original);
        fs::remove_file(&nord).unwrap();
        c.update(Scan::read(p));
        assert!(c.errors.is_empty());
        assert_eq!(c.selected(&s).1.palette, original);
        assert!(!nord.exists());
        install_bundles(p);
        assert!(nord.exists());
    }

    #[test]
    fn editing_default_keeps_a_safe_restore_and_a_clean_base_for_partial_themes() {
        let f = Fixture::new();
        let p = &f.0;
        install_bundles(p);
        fs::write(p.theme(), default_theme()).unwrap();
        let default = p.bundled_themes().join("Default.toml");
        let edited = "[colors]\nbg = '#123456'";
        fs::write(&default, edited).unwrap();
        fs::write(p.themes().join("Partial.toml"), "[colors]\ntext = '#ffffff'").unwrap();
        let mut c = Catalog::load(p);
        assert_eq!(c.installed.len(), 1); // no spurious personal theme
        assert_eq!(c.installed[0].palette.colors.bg, builtin().colors.bg);
        assert_eq!(c.selected(&Settings::default()).1.palette.colors.bg.rgb(), [18, 52, 86]);
        let restored = Settings { theme: c.original_id().into(), ..Settings::default() };
        assert_eq!(c.selected(&restored).1.palette, builtin().palette());
        assert_eq!(fs::read_to_string(&default).unwrap(), edited);
        fs::remove_file(default).unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.bundled.len(), 8);
        assert_eq!(c.original_id(), "default");
        assert_eq!(c.selected(&restored).1.id, "default");
    }

    #[test]
    fn named_themes_cannot_change_behaviour_even_when_the_values_are_invalid() {
        let t = parse(r##"
            [colors]
            accent = "#003355"
            border = "#abCD0080"
            [motion]
            page = 22
            [size]
            cover = "not a size"
            [type]
            font_family = "Not installed"
            [autoscroll]
            speed = 8971
            [tray]
            fps = 30
            [visualizer]
            height = 50
            peaks = false
            [glass]
            blur = 0
            [accent]
            source = "fixed"
            transition_ms = -1
        "##, true).unwrap();
        let mut expected = builtin();
        expected.colors.accent = Hex(Color::from_rgb_u8(0, 51, 85));
        expected.colors.accent_text = Hex(Color::from_rgb_u8(255, 255, 255));
        expected.colors.border = Hex(Color::from_argb_u8(128, 171, 205, 0));
        expected.accent.fallback = expected.colors.accent;
        assert_eq!(t, expected);
        for bad in ["#abc", "#+abcde", "#1234567", "#rrggbb", "ff22dd"] {
            assert!(parse(&format!("[colors]\nbg = {bad:?}"), true).is_err());
        }
    }

    #[test]
    fn old_settings_follow_the_personal_file_and_new_choices_survive_restart() {
        let f = Fixture::new();
        let p = &f.0;
        let original = "[colors]\nbg = \"#010203\"\n[accent]\nsource = 'fixed'\ntransition_ms = 480\n[size]\ncover = 205\n[autoscroll]\nspeed = 800";
        fs::write(p.theme(), original).unwrap();
        let mut s = Settings::from_text("{}").0;
        let mut c = Catalog::load(p);
        let (_, legacy) = c.selected(&s);
        assert_eq!(legacy.id, "legacy");
        assert_eq!(legacy.palette.colors.bg.rgb(), [1, 2, 3]);
        assert!(!c.config(&s, legacy.palette).follow_art);
        s.theme = "daylight".into();
        s.follow_art = Some(true);
        assert!(s.save(&p.settings()));
        let s = Settings::load(&p.settings());
        let (_, chosen) = c.selected(&s);
        assert_eq!(chosen.id, "daylight");
        let cfg = c.config(&s, chosen.palette);
        assert!(cfg.follow_art);
        assert_eq!(cfg.transition, Duration::from_millis(480));
        assert_eq!(c.personal.size.cover, 205.0);
        assert_eq!(c.personal.autoscroll.speed, 800.0);
        assert_eq!(fs::read_to_string(p.theme()).unwrap(), original);
        fs::remove_dir(p.themes()).unwrap();
        fs::write(p.theme(), "[colors").unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.selected(&Settings::default()).1.palette.colors.bg.rgb(), [1, 2, 3]);
        assert_eq!(Catalog::load(p).selected(&Settings::default()).1.id, "default");
    }

    #[test]
    fn discovery_uses_filenames_keeps_good_edits_and_recovers_after_removal() {
        let f = Fixture::new();
        let p = &f.0;
        let mut c = Catalog::load(p);
        let s = Settings { theme: "file:Night Sky.TOML".into(), ..Settings::default() };
        assert_eq!(c.selected(&s).1.id, "default");
        let file = p.themes().join("Night Sky.TOML");
        fs::write(p.themes().join("readme.txt"), "not a theme").unwrap();
        fs::create_dir(p.themes().join("folder.toml")).unwrap();
        fs::write(p.themes().join("broken.toml"), "[bad").unwrap();
        fs::write(p.themes().join("nord.toml"), "[meta]\nname = 'Nord'").unwrap();
        let original = "[meta]\nname = 'Nord'\nauthor = 'A'\nversion = '2'\n[colors]\ntext_faint = \"#6f6a7c\"";
        fs::write(&file, original).unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.errors, ["broken.toml"]);
        assert_eq!(c.installed.len(), 2);
        let (_, selected) = c.selected(&s);
        assert_eq!(selected.id, s.theme);
        assert_eq!(selected.choice().author, "A · 2");
        assert_eq!(selected.palette.colors.text_faint.rgb(), [111, 106, 124]); // no legacy migration
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        for text in ["[colors]\nbg = 'bad'", "", "[colors", "[colors]\ntext = 1"] {
            fs::write(&file, text).unwrap();
            c.update(Scan::read(p));
            assert_eq!(c.selected(&s).1.meta.name, "Nord");
            assert_eq!(Catalog::load(p).selected(&s).1.id, "default");
        }
        fs::remove_file(&file).unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.selected(&s).1.id, "default");
        fs::write(&file, "[colors]\nbg = \"#100011\"").unwrap();
        c.update(Scan::read(p));
        assert_eq!(c.selected(&s).1.meta.name, "Night Sky");
        assert_eq!(c.selected(&s).1.palette.colors.bg.rgb(), [16, 0, 17]);
        assert!(s.save(&p.settings()));
        assert_eq!(Catalog::load(p).selected(&Settings::load(&p.settings())).1.id, s.theme);
        let escape = Settings { theme: "file:../theme.toml".into(), ..s };
        assert_eq!(c.selected(&escape).1.id, "default");
    }
}
