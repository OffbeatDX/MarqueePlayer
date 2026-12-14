//! Single integration test binary for `player-core` (avoids linking 15 separate test binaries).

mod common;

#[path = "integration/crossfade.rs"]
mod crossfade;
#[path = "integration/crossfade_rates.rs"]
mod crossfade_rates;
#[path = "integration/ended.rs"]
mod ended;
#[path = "integration/eq.rs"]
mod eq;
#[path = "integration/fades.rs"]
mod fades;
#[path = "integration/formats.rs"]
mod formats;
#[path = "integration/fuzz.rs"]
mod fuzz;
#[path = "integration/gapless.rs"]
mod gapless;
#[path = "integration/growing.rs"]
mod growing;
#[path = "integration/live.rs"]
mod live;
#[path = "integration/output_switch.rs"]
mod output_switch;
#[path = "integration/resample.rs"]
mod resample;
#[cfg(windows)]
#[path = "integration/slow_open.rs"]
mod slow_open;
#[path = "integration/stopped.rs"]
mod stopped;
#[path = "integration/surround.rs"]
mod surround;
