//! Middle-click autoscroll, as Chrome, Edge and Firefox do it on Windows.
//!
//! A middle click on something that scrolls turns the mode on and leaves an anchor mark
//! where it was; the content then scrolls toward the side the pointer is on, faster the
//! further it is from the anchor, with a dead zone around the anchor where nothing moves.
//! Any mouse button, the wheel or Esc turns it off (the press that does is not passed on),
//! and so does going elsewhere: a page change, the window losing focus. Held form: press,
//! drag, release: the release ends it if the pointer went beyond the dead zone while the
//! button was held; a quick click without moving leaves it on.
//!
//! Split three ways:
//!
//! - [`Machine`] is the mode, pure and unit-tested: inputs in, what to do out.
//! - [`speed`] is the curve, also pure: gentle just past the dead zone, accelerating with
//!   distance (a power law, `[autoscroll]` in theme.toml).
//! - The UI (`Autoscroll` in stores.slint, `ScrollDriver` / `AutoFlickable` in
//!   widgets.slint) finds the area under the press and moves it. A press bumps
//!   `Autoscroll.probe`; every scroll area under the anchor claims the axes it can scroll,
//!   the innermost (smallest) on the highest layer winning each axis, so a horizontal shelf
//!   takes the horizontal axis and the page around it the vertical one, as in browsers.
//!   Panels over the page (sidebars, the player bar, the pill) block what is under them.
//!   The winning area then scrolls itself on the frame clock (`animation-tick()`) at the
//!   speed set here, only while it has somewhere to go: stopped at an end, in the dead zone
//!   or with the mode off, nothing runs.
//!
//! Input comes from winit (`install`), before Slint sees it, so a middle press never
//! reaches the elements under it (no album opens, no drag starts, no window move) and the
//! press that ends the mode is not a click. The bench feeds the same `handle` and
//! dispatches what it lets through.

use std::cell::{Cell, RefCell};

use slint::ComponentHandle;

use crate::{AppWindow, MenuStore};

/// The curve and the dead zone (theme.toml `[autoscroll]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Logical px around the anchor where nothing moves, on each axis; also how far the
    /// pointer must go while the button is held for the release to end the mode.
    pub dead_zone: f32,
    /// Px per second 100 px beyond the dead zone.
    pub speed: f32,
    /// How fast the speed grows with distance (1 is linear).
    pub exponent: f32,
    /// The fastest it goes, px per second.
    pub max_speed: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { dead_zone: 15.0, speed: 600.0, exponent: 1.8, max_speed: 12_000.0 }
    }
}

/// Speed (logical px per second) for the pointer `offset` px from the anchor on one axis.
/// Positive scrolls toward the end of the content (right, down).
pub fn speed(cfg: &Config, offset: f32) -> f32 {
    let beyond = offset.abs() - cfg.dead_zone;
    if beyond <= 0.0 || !beyond.is_finite() {
        return 0.0;
    }
    let v = (cfg.speed * (beyond / 100.0).powf(cfg.exponent.max(0.1))).min(cfg.max_speed);
    v.copysign(offset)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Other,
}

impl Button {
    fn bit(self) -> u8 {
        match self {
            Button::Left => 1,
            Button::Right => 2,
            Button::Middle => 4,
            Button::Other => 8,
        }
    }
}

/// What reaches the window (positions in logical px, window coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Press(Button, f32, f32),
    Release(Button, f32, f32),
    Move(f32, f32),
    Wheel,
    Escape,
    EscapeUp,
    /// The window lost the keyboard focus (deactivated, hidden, minimized).
    FocusLost,
    /// Something took the user elsewhere: a page change, another Settings section.
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    /// The middle button is still down from the press that started it.
    Held { moved: bool },
    /// Clicked on; stays until something ends it.
    Toggled,
}

/// What `Machine::input` asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Keep the event from the UI.
    pub consume: bool,
    /// Turn the mode on with the anchor here: find the area under it.
    pub start: Option<(f32, f32)>,
    /// Turn the mode off.
    pub stop: bool,
    /// The new speed (px per second on each axis).
    pub velocity: Option<(f32, f32)>,
}

/// The mode. `engaged` (the UI found something to scroll under the press) matters only
/// for the presses, the wheel and Esc that would end it: a middle click on something that
/// does not scroll does nothing, and the next click must reach the UI as usual.
#[derive(Debug)]
pub struct Machine {
    pub mode: Mode,
    anchor: (f32, f32),
    pointer: (f32, f32),
    /// Buttons whose release is not passed on (their press was not).
    swallow: u8,
    swallow_esc: bool,
}

impl Default for Machine {
    fn default() -> Self {
        Self { mode: Mode::Off, anchor: (0.0, 0.0), pointer: (0.0, 0.0), swallow: 0, swallow_esc: false }
    }
}

impl Machine {
    pub fn is_on(&self) -> bool {
        self.mode != Mode::Off
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    fn velocity(&self, cfg: &Config) -> (f32, f32) {
        (speed(cfg, self.pointer.0 - self.anchor.0), speed(cfg, self.pointer.1 - self.anchor.1))
    }

    fn off(&mut self, out: &mut Outcome) {
        if self.mode != Mode::Off {
            self.mode = Mode::Off;
            out.stop = true;
            out.velocity = Some((0.0, 0.0));
        }
    }

    /// `enabled`: the setting; `menu_open`: a context menu is up (a middle press then goes
    /// to the menu, which closes on any press, as before).
    pub fn input(&mut self, ev: Input, cfg: &Config, engaged: bool, enabled: bool, menu_open: bool) -> Outcome {
        let mut out = Outcome::default();
        // The press that started it found nothing to scroll: as if it never happened.
        if self.is_on() && !engaged && matches!(ev, Input::Press(..) | Input::Wheel | Input::Escape) {
            self.off(&mut out);
        }
        match ev {
            Input::Move(x, y) => {
                self.pointer = (x, y);
                if let Mode::Held { moved } = &mut self.mode {
                    let (dx, dy) = (x - self.anchor.0, y - self.anchor.1);
                    if dx.abs() > cfg.dead_zone || dy.abs() > cfg.dead_zone {
                        *moved = true;
                    }
                }
                if self.is_on() {
                    out.velocity = Some(self.velocity(cfg));
                }
            }
            Input::Press(b, x, y) => {
                self.pointer = (x, y);
                if self.is_on() {
                    // Any button ends it, and that press is not a click.
                    self.off(&mut out);
                    self.swallow |= b.bit();
                    out.consume = true;
                } else if b == Button::Middle && enabled && !menu_open {
                    self.mode = Mode::Held { moved: false };
                    self.anchor = (x, y);
                    self.swallow |= b.bit();
                    out.consume = true;
                    out.start = Some((x, y));
                    out.velocity = Some((0.0, 0.0));
                }
            }
            Input::Release(b, x, y) => {
                self.pointer = (x, y);
                if b == Button::Middle
                    && let Mode::Held { moved } = self.mode
                {
                    if moved || (x - self.anchor.0).abs() > cfg.dead_zone || (y - self.anchor.1).abs() > cfg.dead_zone {
                        self.off(&mut out);
                    } else {
                        self.mode = Mode::Toggled;
                    }
                }
                if self.swallow & b.bit() != 0 {
                    self.swallow &= !b.bit();
                    out.consume = true;
                }
            }
            Input::Wheel => {
                if self.is_on() {
                    self.off(&mut out);
                    out.consume = true;
                }
            }
            Input::Escape => {
                if self.is_on() {
                    self.off(&mut out);
                    self.swallow_esc = true;
                    out.consume = true;
                }
            }
            Input::EscapeUp => {
                out.consume = std::mem::take(&mut self.swallow_esc);
            }
            Input::FocusLost => {
                self.off(&mut out);
                // Releases may never come back to this window.
                self.swallow = 0;
                self.swallow_esc = false;
            }
            Input::Away => self.off(&mut out),
        }
        out
    }
}

// ---- The app's side ---------------------------------------------------------------

thread_local! {
    static MACHINE: RefCell<Machine> = RefCell::new(Machine::default());
    static CONFIG: Cell<Config> = Cell::new(Config::default());
}

/// theme.toml `[autoscroll]`.
pub fn set_config(cfg: Config) {
    CONFIG.with(|c| c.set(cfg));
}

pub fn config() -> Config {
    CONFIG.with(Cell::get)
}

#[cfg(any(feature = "bench", target_os = "linux"))]
/// Is the mode on (for the bench, and Linux's window edges, which wait while it is)?
pub fn mode() -> Mode {
    MACHINE.with(|m| m.borrow().mode)
}

/// Run one input through the mode and apply what it asks for to the UI. Returns whether
/// the event is kept from the UI.
pub fn handle(app: &AppWindow, ev: Input) -> bool {
    let g = app.global::<crate::Autoscroll>();
    let cfg = config();
    let out = MACHINE.with(|m| {
        let mut m = m.borrow_mut();
        // Ended from the UI's side (a page change) since the last input.
        if m.is_on() && !g.get_on() {
            m.input(Input::Away, &cfg, true, true, false);
        }
        m.input(ev, &cfg, g.get_engaged(), g.get_enabled(), app.global::<MenuStore>().get_open())
    });
    if let Some((x, y)) = out.start {
        // Fresh claims, then ask every area under the anchor.
        g.set_x_owner(0);
        g.set_y_owner(0);
        g.set_x_layer(-1);
        g.set_y_layer(-1);
        g.set_x_area(f32::MAX);
        g.set_y_area(f32::MAX);
        g.set_top_layer(-1);
        g.set_anchor_x(x);
        g.set_anchor_y(y);
        g.set_on(true);
        g.set_probe(g.get_probe().wrapping_add(1));
        log::debug!("autoscroll: on at {x:.0},{y:.0}");
    }
    if let Some((vx, vy)) = out.velocity {
        if g.get_vx() != vx {
            g.set_vx(vx);
        }
        if g.get_vy() != vy {
            g.set_vy(vy);
        }
    }
    if out.stop {
        g.set_on(false);
        log::debug!("autoscroll: off ({ev:?})");
    }
    if out.start.is_some() || out.stop {
        refresh_cursor(app);
    }
    out.consume
}

/// The pointer's cursor (the scroll cursor while on, whatever is under it after) and the
/// hover states follow the next pointer move; send one where the pointer is, once the
/// areas have claimed the press (their change handlers run on the next turn of the event
/// loop, so two turns from now).
fn refresh_cursor(app: &AppWindow) {
    let weak = app.as_weak();
    let _ = slint::invoke_from_event_loop(move || {
        let _ = slint::invoke_from_event_loop(move || {
            let Some(app) = weak.upgrade() else { return };
            let (x, y) = MACHINE.with(|m| m.borrow().pointer());
            app.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
        });
    });
}

/// Something in the UI took the user elsewhere (`Autoscroll.stop()`).
pub fn away(app: &AppWindow) {
    handle(app, Input::Away);
}

/// Take the window's input before Slint does (winit's event hook).
pub fn install(app: &AppWindow) {
    use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
    use slint::winit_030::winit::keyboard::{Key, NamedKey};
    use slint::winit_030::{EventResult, WinitWindowAccessor};

    let weak = app.as_weak();
    app.window().on_winit_window_event(move |w, ev| {
        let Some(app) = weak.upgrade() else { return EventResult::Propagate };
        crate::wakes::note(&crate::wakes::WINDOW_EVENTS);
        if matches!(ev, WindowEvent::RedrawRequested) {
            crate::wakes::note(&crate::wakes::REDRAWS);
        }
        // Covered or seen again (macOS, X11): what runs only while the window shows follows;
        // Slint sees it too.
        if let WindowEvent::Occluded(o) = ev {
            crate::ticker::occluded(*o);
        }
        // What the system's window module takes first (Linux: the caption's resize edges and
        // buttons, side buttons, file drops, the window-level pin keys).
        if crate::platform::window::winit_event(&app, w, ev) {
            return EventResult::PreventDefault;
        }
        // The interface size: the monitor's scale factor, Ctrl and the wheel, a pinch.
        if crate::zoom::winit_event(&app, w, ev) {
            return EventResult::PreventDefault;
        }
        let at = || MACHINE.with(|m| m.borrow().pointer());
        let input = match ev {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor() as f64);
                Input::Move(p.x, p.y)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                    _ => Button::Other,
                };
                let (x, y) = at();
                match state {
                    ElementState::Pressed => Input::Press(b, x, y),
                    ElementState::Released => Input::Release(b, x, y),
                }
            }
            WindowEvent::MouseWheel { .. } => Input::Wheel,
            WindowEvent::KeyboardInput { event, .. } if event.logical_key == Key::Named(NamedKey::Escape) => match event.state {
                ElementState::Pressed => Input::Escape,
                ElementState::Released => Input::EscapeUp,
            },
            WindowEvent::Focused(false) => Input::FocusLost,
            _ => return EventResult::Propagate,
        };
        if handle(&app, input) { EventResult::PreventDefault } else { EventResult::Propagate }
    });
}
