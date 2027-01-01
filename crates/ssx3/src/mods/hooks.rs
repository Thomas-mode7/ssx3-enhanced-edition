// SPDX-License-Identifier: MIT
//! The only door between the original front end and the mods: each function
//! here is one call in `lib.rs`.

use ssx3_engine::Engine;
use ssx3_engine::ssx3_plugin::{HookError, Hooks, Plugin};
use winit::event::WindowEvent;
use winit::window::Window;

use super::{MODULES, config, free_cam, overlay, rumble, saves};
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

/// F2, the overlay's keys and mouse, then the keys of the mods. True: the
/// event is used up.
pub fn window_event(window: Option<&Window>, engine: &mut Engine, event: &WindowEvent) -> bool {
    if overlay::with(|o| o.window_event(window, engine, event)) {
        return true;
    }
    saves::window_event(event);
    false
}

/// L3+R3 (overlay) on pad 1 while the game runs (`buttons`: libpad bits), and
/// the photo mode, which keeps the whole pad to itself.
pub fn pad_state(pad: &mut (u16, [u8; 4]), window: Option<&Window>, engine: &mut Engine) {
    overlay::with(|o| o.pad_state(pad.0, window, engine));
    if !overlay_open() {
        free_cam::pad_state(pad, engine);
    }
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

/// Pass the game's vibration on to the controllers; none while `paused`.
pub fn drive_rumble(gilrs: Option<&mut gilrs::Gilrs>, paused: bool) {
    rumble::drive(gilrs, !paused);
}

/// The program ends: no motor keeps running.
pub fn stop_rumble(gilrs: Option<&mut gilrs::Gilrs>) {
    rumble::stop(gilrs);
}

/// Hand the overlay's image (or none) to the presenter.
pub fn draw_overlay(presenter: &mut Presenter, window: Option<&Window>) {
    overlay::with(|o| o.draw(presenter, window));
}
