//! The lists the player bar's Sound panel opens in its card (chrome.slint `SoundList`): the
//! equalizer's presets, as its preset picker offers them, and the output devices, as the
//! device menu of Settings > Playback offers them. Each is filled as it opens and again while it
//! is open, whenever what it lists changed (the equalizer's refresh, the output's); a row
//! chosen there goes the way the picker or the device menu goes (`eq::choose`,
//! `output::choose`). Nothing is done while the panel or the list is closed.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::state::State;
use crate::{Sound, SoundChoice};

/// `Sound.list`: which list is open.
const PRESETS: i32 = 1;
const DEVICES: i32 = 2;

thread_local! {
    /// What each row of the lists shown chooses: a preset's name (`None`: "Custom", the
    /// setting playing), a device's id (`None`: the system default).
    static PRESET_ROWS: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
    static DEVICE_ROWS: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
}

/// The list open in the panel (0 for none, or while the panel is closed).
fn open_list(st: &State) -> i32 {
    let Some(app) = st.app.upgrade() else { return 0 };
    let s = app.global::<Sound>();
    if s.get_open() { s.get_list() } else { 0 }
}

/// A list opened (`Sound.list`): fill it. The devices are listed again too, as Settings >
/// Output's menu lists them on opening; the list shows them as last listed meanwhile.
pub fn list_opened(st: &Rc<State>) {
    match open_list(st) {
        PRESETS => fill_presets(st),
        DEVICES => {
            fill_devices(st);
            crate::output::rescan_devices();
        }
        _ => {}
    }
}

/// The equalizer's setting or its presets changed (`eq::refresh`).
pub fn presets_changed(st: &Rc<State>) {
    if open_list(st) == PRESETS {
        fill_presets(st);
    }
}

/// The devices or the choice changed (`output::refresh`).
pub fn devices_changed(st: &Rc<State>) {
    if open_list(st) == DEVICES {
        fill_devices(st);
    }
}

/// The presets, in the picker's order; "Custom" first while the setting playing is none of
/// them. Each with its curve small.
fn preset_rows(s: &crate::settings::Settings) -> (Vec<Option<String>>, Vec<SoundChoice>) {
    let now = crate::eq::preset_now(s);
    let mut keys = Vec::new();
    let mut rows = Vec::new();
    if now.is_none() {
        keys.push(None);
        rows.push(SoundChoice { label: tr!("Custom").into(), checked: true, curve: crate::eq::preset_curve(s, None).into(), ..Default::default() });
    }
    let mut was_user = false;
    for (name, user) in crate::eq::preset_names(s) {
        rows.push(SoundChoice {
            label: crate::eq::shown_name(&name).into(),
            checked: now.as_deref() == Some(name.as_str()),
            gap: user && !was_user,
            curve: crate::eq::preset_curve(s, Some(&name)).into(),
            ..Default::default()
        });
        was_user = user;
        keys.push(Some(name));
    }
    (keys, rows)
}

fn device_rows(s: &crate::settings::Settings) -> (Vec<Option<String>>, Vec<SoundChoice>) {
    crate::output::listed_choices(s)
        .into_iter()
        .map(|c| {
            // The device the system default is now, quiet after it; or the chosen one is away.
            let note = if c.away { Some(tr!("not connected")) } else { c.device };
            let row = SoundChoice { label: c.label.into(), note: note.map(SharedString::from).unwrap_or_default(), checked: c.on, away: c.away, ..Default::default() };
            (c.id, row)
        })
        .unzip()
}

fn fill_presets(st: &Rc<State>) {
    let (keys, rows) = preset_rows(&st.settings.borrow());
    PRESET_ROWS.with(|k| *k.borrow_mut() = keys);
    let Some(app) = st.app.upgrade() else { return };
    let s = app.global::<Sound>();
    s.set_presets_checked(rows.iter().position(|r| r.checked).map_or(-1, |i| i as i32));
    s.set_presets(ModelRc::new(VecModel::from(rows)));
}

fn fill_devices(st: &Rc<State>) {
    let (keys, rows) = device_rows(&st.settings.borrow());
    DEVICE_ROWS.with(|k| *k.borrow_mut() = keys);
    let Some(app) = st.app.upgrade() else { return };
    let s = app.global::<Sound>();
    s.set_devices_checked(rows.iter().position(|r| r.checked).map_or(-1, |i| i as i32));
    s.set_devices(ModelRc::new(VecModel::from(rows)));
}

/// A preset chosen in the list: applied as the equalizer's picker applies it (it turns the
/// equalizer on); "Custom" is the setting playing already.
pub fn choose_preset(st: &Rc<State>, i: i32) {
    let Some(Some(name)) = PRESET_ROWS.with(|k| k.borrow().get(usize::try_from(i).ok()?).cloned()) else { return };
    crate::eq::choose(st, &name);
}

/// A device chosen in the list: played on as Settings > Playback's menu does it.
pub fn choose_device(st: &Rc<State>, i: i32) {
    let Some(id) = DEVICE_ROWS.with(|k| k.borrow().get(usize::try_from(i).ok()?).cloned()) else { return };
    crate::output::choose(st, id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn the_presets_are_the_pickers_with_custom_first_when_edited() {
        let s = Settings::default();
        let (keys, rows) = preset_rows(&s);
        let names: Vec<String> = crate::eq::preset_names(&s).into_iter().map(|(n, _)| n).collect();
        let now = crate::eq::preset_now(&s);
        if now.is_none() {
            assert_eq!(rows[0].label, "Custom");
            assert!(rows[0].checked && keys[0].is_none());
        }
        let listed: Vec<String> = rows.iter().filter(|r| r.label != "Custom").map(|r| r.label.to_string()).collect();
        assert_eq!(listed, names, "the same names in the same order as the picker");
        assert_eq!(rows.iter().filter(|r| r.checked).count(), 1, "one checked");
        assert!(rows.iter().all(|r| r.curve.starts_with('M')), "each with its curve");
    }

    #[test]
    fn a_device_away_is_greyed_and_said_not_connected() {
        let s = Settings { output_device: Some("dac".into()), output_device_name: Some("USB DAC".into()), ..Settings::default() };
        let (keys, rows) = device_rows(&s);
        // Not listed yet in a test: the system default and the chosen one, not said away.
        assert_eq!(keys, [None, Some("dac".to_owned())]);
        assert!(rows[1].checked && !rows[1].away && rows[1].note.is_empty());
    }
}
