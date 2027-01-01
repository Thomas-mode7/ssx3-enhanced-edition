// SPDX-License-Identifier: MIT
//! The only door between the original front end and the mods: each function
//! here is one call in `lib.rs`.

use ssx3_engine::Engine;
use ssx3_engine::ssx3_plugin::{HookError, Hooks, Plugin};
use winit::event::WindowEvent;
use winit::window::Window;

use super::{MODULES, config, free_solo, overlay};
use crate::present::Presenter;

/// The mods as one Rust plugin, so that the engine installs their hooks last
/// and `SSX3_PLUGINS=0` turns them off like any other.
struct DirectorsCut;

impl Plugin for DirectorsCut {
    fn id(&self) -> &str {
        "directors-cut"
    }

    fn install(&self, hooks: &mut Hooks<'_>) -> Result<(), HookError> {
        MODULES.iter().try_for_each(|m| (m.install)(hooks))
    }
}

/// Load the configuration and add the mods to the plugins of this run.
pub fn plugins(mut plugins: Vec<Box<dyn Plugin>>) -> Vec<Box<dyn Plugin>> {
    config::load();
    plugins.push(Box::new(DirectorsCut));
    plugins
}

/// The headless runner plays the original game (its scripts and replays need
/// it), unless `SSX3_MODS_CONFIG` names a configuration.
pub fn headless_plugins(list: Vec<Box<dyn Plugin>>) -> Vec<Box<dyn Plugin>> {
    if ssx3_core::config::var_os("SSX3_MODS_CONFIG").is_some() {
        plugins(list)
    } else {
        list
    }
}

/// Whether the overlay is shown (the game is paused meanwhile).
pub fn overlay_open() -> bool {
    overlay::with(|o| o.is_open())
}

/// F2, and the overlay's keys and mouse. True: the event is used up.
pub fn window_event(window: Option<&Window>, engine: &mut Engine, event: &WindowEvent) -> bool {
    overlay::with(|o| o.window_event(window, engine, event))
}

/// L3+R3 (overlay) and L3 (Free Solo) on pad 1 while the game runs
/// (`buttons`: libpad bits). Its right stick may turn the head instead.
pub fn pad_state(
    (buttons, sticks): &mut (u16, [u8; 4]),
    window: Option<&Window>,
    engine: &mut Engine,
) {
    let buttons = *buttons;
    overlay::with(|o| o.pad_state(buttons, window, engine));
    free_solo::pad_state(buttons, sticks, overlay_open());
}

/// The headless runner's pad 1 at `frame`, for L3 and the right stick:
/// `SSX3_STICKS="frame:x:y:frames,..."`, x and y as the pad gives them (0 to
/// 255, right and down up, 128 at rest).
pub fn headless_pad(frame: u64, buttons: u16, engine: &mut Engine) {
    let script = ssx3_core::config::var("SSX3_STICKS");
    let mut sticks = [0x80; 4];
    if let Some(s) = script.as_deref().and_then(|s| scripted_stick(s, frame)) {
        sticks = s;
    }
    free_solo::pad_state(buttons, &mut sticks, false);
    if script.is_some() {
        engine.set_sticks(0, sticks);
    }
}

/// `from:x:y:frames`, and the left stick's two after them if it moves too.
fn scripted_stick(script: &str, frame: u64) -> Option<[u8; 4]> {
    script.split(',').find_map(|e| {
        let mut p = e.trim().split(':');
        let from: u64 = p.next()?.parse().ok()?;
        let (x, y) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        let frames: u64 = p.next()?.parse().ok()?;
        let mut left = || p.next().map_or(Some(0x80), |v| v.parse().ok());
        let left = [left()?, left()?];
        (from..from.saturating_add(frames))
            .contains(&frame)
            .then_some([x, y, left[0], left[1]])
    })
}

/// One displayed frame of the overlay: controller navigation, and the game
/// frames that show a change behind it. False when it is closed.
pub fn overlay_frame(
    pads: &mut Option<gilrs::Gilrs>,
    window: Option<&Window>,
    engine: &mut Engine,
) -> bool {
    overlay::with(|o| o.frame(pads, window, engine))
}

/// Hand the overlay's image (or none) to the presenter.
pub fn draw_overlay(presenter: &mut Presenter, window: Option<&Window>) {
    overlay::with(|o| o.draw(presenter, window));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_scripted_stick_is_held_for_its_frames() {
        let at = |f| super::scripted_stick("100:255:128:10, 200:128:0:5:128:0", f);
        assert_eq!(at(99), None);
        assert_eq!(at(109), Some([255, 128, 128, 128]));
        assert_eq!(at(110), None);
        assert_eq!(at(204), Some([128, 0, 128, 0]));
    }
}
