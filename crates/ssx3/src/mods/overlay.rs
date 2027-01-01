// SPDX-License-Identifier: MIT
//! The configuration overlay (F2, or L3+R3 on a controller), drawn with
//! egui. The game is paused while it is open; a change that acts on the
//! game runs a few frames so that the image behind shows it.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use egui::{Align, Key, Layout, RichText, ViewportId, pos2, vec2};
use ssx3_engine::Engine;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::Window;

use super::config::{self, ModsConfig};
use super::free_solo_start;
use super::raster::Raster;
use super::{MODULES, Status};
use crate::present::Presenter;

/// The overlay's size in egui points.
const SIZE: egui::Vec2 = vec2(640.0, 440.0);
/// Game frames run after a change.
const PREVIEW: u32 = 3;
/// libpad bits of L3 and R3.
const CHORD: u16 = 1 << 1 | 1 << 2;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(50);
const ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 130, 40);

pub struct Overlay {
    ctx: egui::Context,
    raster: Raster,
    open: bool,
    /// Open to ask where Free Solo starts, in place of the pages.
    question: bool,
    /// It is answered: to close.
    answered: bool,
    /// The chord is still held from the last time it was used.
    chord_held: bool,
    events: Vec<egui::Event>,
    /// The held direction of the controller, and when it repeats.
    held: Option<(Key, Instant)>,
    /// The mouse in window pixels.
    mouse: egui::Pos2,
    module: usize,
    preview: u32,
    dirty: bool,
    image: (usize, usize),
    started: Instant,
}

thread_local! {
    /// The window's thread owns it (winit calls from one thread).
    static OVERLAY: RefCell<Overlay> = RefCell::new(Overlay::new());
}

pub fn with<R>(f: impl FnOnce(&mut Overlay) -> R) -> R {
    OVERLAY.with_borrow_mut(f)
}

/// Pixels per point, image size and top left corner in a `w` x `h` window
/// (the presenter centres the image).
fn placement(w: f32, h: f32) -> (f32, (usize, usize), egui::Pos2) {
    let ppp = (w * 0.9 / SIZE.x).min(h * 0.9 / SIZE.y).clamp(0.5, 3.0);
    let size = ((SIZE.x * ppp) as usize, (SIZE.y * ppp) as usize);
    let corner = pos2(
        ((w - size.0 as f32) / 2.0).floor().max(0.0),
        ((h - size.1 as f32) / 2.0).floor().max(0.0),
    );
    (ppp, size, corner)
}

fn window_size(window: Option<&Window>) -> (f32, f32) {
    window.map_or((960.0, 672.0), |w| {
        let s = w.inner_size();
        (s.width.max(1) as f32, s.height.max(1) as f32)
    })
}

fn egui_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::Tab => Key::Tab,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        KeyCode::Space => Key::Space,
        _ => return None,
    })
}

impl Overlay {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| {
            s.animation_time = 0.0;
            s.spacing.item_spacing = vec2(8.0, 7.0);
            s.spacing.slider_width = 190.0;
            s.visuals.selection.bg_fill = egui::Color32::from_rgb(150, 70, 15);
            s.visuals.panel_fill = egui::Color32::from_rgba_unmultiplied(12, 20, 36, 235);
        });
        Overlay {
            ctx,
            raster: Raster::default(),
            open: false,
            question: false,
            answered: false,
            chord_held: false,
            events: Vec::new(),
            held: None,
            mouse: egui::Pos2::ZERO,
            module: 0,
            preview: 0,
            dirty: true,
            image: (0, 0),
            started: Instant::now(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn toggle(&mut self, window: Option<&Window>, engine: &mut Engine) {
        self.open = !self.open;
        self.dirty = true;
        self.events.clear();
        self.held = None;
        if self.open {
            engine.pause();
        } else {
            (self.question, self.answered) = (false, false);
            config::save();
            self.preview = 0;
            engine.resume();
        }
        if let Some(w) = window {
            w.set_cursor_visible(self.open);
        }
    }

    fn key(&mut self, key: Key) {
        // Arrows move the focus from a widget to the next: without one yet,
        // take the first.
        let arrow = matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
        );
        let key = if arrow && self.ctx.memory(|m| m.focused()).is_none() {
            Key::Tab
        } else {
            key
        };
        for pressed in [true, false] {
            self.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    pub fn window_event(
        &mut self,
        window: Option<&Window>,
        engine: &mut Engine,
        event: &WindowEvent,
    ) -> bool {
        if let WindowEvent::KeyboardInput { event, .. } = event {
            let PhysicalKey::Code(code) = event.physical_key else {
                return false;
            };
            // Releases always reach the game: no key stays held there.
            if event.state != ElementState::Pressed {
                return false;
            }
            if code == KeyCode::F2 || (self.open && code == KeyCode::Escape) {
                if !event.repeat {
                    self.toggle(window, engine);
                }
                return true;
            }
            if !self.open || matches!(code, KeyCode::F11 | KeyCode::F12) {
                return false;
            }
            if let Some(k) = egui_key(code) {
                self.key(k);
            }
            return true;
        }
        if !self.open {
            return false;
        }
        match event {
            WindowEvent::CloseRequested => {
                config::save();
                false
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = pos2(position.x as f32, position.y as f32);
                let pos = self.pointer(window);
                self.events.push(egui::Event::PointerMoved(pos));
                true
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let pos = self.pointer(window);
                self.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: *state == ElementState::Pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                true
            }
            _ => false,
        }
    }

    /// The mouse in egui points.
    fn pointer(&self, window: Option<&Window>) -> egui::Pos2 {
        let (w, h) = window_size(window);
        let (ppp, _, corner) = placement(w, h);
        ((self.mouse - corner) / ppp).to_pos2()
    }

    /// Whether L3+R3 has just been pressed.
    fn chord(&mut self, down: bool) -> bool {
        let pressed = down && !self.chord_held;
        self.chord_held = down;
        pressed
    }

    pub fn pad_state(&mut self, buttons: u16, window: Option<&Window>, engine: &mut Engine) {
        if self.open {
            return; // A preview frame: `frame` reads the controller.
        }
        let chord = self.chord(buttons & CHORD == CHORD);
        self.question = !chord && free_solo_start::take_question();
        if chord || self.question {
            self.toggle(window, engine);
        }
    }

    pub fn frame(
        &mut self,
        pads: &mut Option<gilrs::Gilrs>,
        window: Option<&Window>,
        engine: &mut Engine,
    ) -> bool {
        if !self.open {
            return false;
        }
        if let Some(g) = pads.as_mut() {
            self.poll_pad(g, window, engine);
            if !self.open {
                return false;
            }
        }
        if self.answered {
            self.toggle(window, engine);
            return false;
        }
        if self.preview > 0 {
            self.preview -= 1;
            engine.set_pad(0, 0);
            engine.set_sticks(0, [0x80; 4]);
            // (A game that halts here ends the app at its next step.)
            engine.step();
        }
        true
    }

    fn poll_pad(&mut self, g: &mut gilrs::Gilrs, window: Option<&Window>, engine: &mut Engine) {
        use gilrs::Button;
        let direction = |b: Button| {
            Some(match b {
                Button::DPadUp => Key::ArrowUp,
                Button::DPadDown => Key::ArrowDown,
                Button::DPadLeft => Key::ArrowLeft,
                Button::DPadRight => Key::ArrowRight,
                _ => return None,
            })
        };
        let mut close = false;
        while let Some(ev) = g.next_event() {
            match ev.event {
                gilrs::EventType::ButtonPressed(Button::South, _) => self.key(Key::Enter),
                gilrs::EventType::ButtonPressed(Button::East, _) => close = true,
                gilrs::EventType::ButtonPressed(b, _) => {
                    if let Some(k) = direction(b) {
                        self.key(k);
                        self.held = Some((k, Instant::now() + REPEAT_AFTER));
                    }
                }
                gilrs::EventType::ButtonReleased(b, _) => {
                    if self.held.is_some_and(|(k, _)| direction(b) == Some(k)) {
                        self.held = None;
                    }
                }
                gilrs::EventType::Disconnected => self.held = None,
                _ => {}
            }
        }
        if let Some((k, at)) = self.held
            && Instant::now() >= at
        {
            self.key(k);
            self.held = Some((k, Instant::now() + REPEAT_EVERY));
        }
        let down = g.gamepads().next().is_some_and(|(_, p)| {
            p.is_pressed(Button::LeftThumb) && p.is_pressed(Button::RightThumb)
        });
        if self.chord(down) || close {
            self.toggle(window, engine);
        }
    }

    pub fn draw(&mut self, presenter: &mut Presenter, window: Option<&Window>) {
        if !self.open {
            presenter.set_overlay(None);
            return;
        }
        let (w, h) = window_size(window);
        let (ppp, size, _) = placement(w, h);
        if !self.dirty && self.events.is_empty() && self.image == size {
            return; // The presenter keeps the last image.
        }
        let mut c = config::get();
        let before = c.clone();
        let px = self.paint(&mut c, ppp, size);
        if c != before {
            if (c.enabled, &c.graphics_env) != (before.enabled, &before.graphics_env) {
                self.preview = PREVIEW;
            }
            config::set(c);
            self.dirty = true;
        }
        presenter.set_overlay(Some((size.0 as u32, size.1 as u32, &px)));
    }

    /// Run the interface once and draw it.
    fn paint(&mut self, c: &mut ModsConfig, ppp: f32, size: (usize, usize)) -> Vec<u32> {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), SIZE)),
            time: Some(self.started.elapsed().as_secs_f64()),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        let ctx = self.ctx.clone();
        let mut out = ctx.run_ui(input, |ui| {
            if self.question {
                egui::CentralPanel::default()
                    .show(ui, |ui| self.answered |= free_solo_start::question(ui));
            } else {
                contents(ui, &mut self.module, c);
            }
        });
        for (id, deltas) in &out.textures_delta.set {
            for d in deltas {
                self.raster.set_texture(*id, d);
            }
        }
        let shapes = std::mem::take(&mut out.shapes);
        let primitives = ctx.tessellate(shapes, out.pixels_per_point);
        let px = self
            .raster
            .draw(&primitives, out.pixels_per_point, size.0, size.1);
        for id in &out.textures_delta.free {
            self.raster.free_texture(*id);
        }
        // (egui panics on deltas dropped without this.)
        out.textures_delta.clear();
        self.image = size;
        self.dirty = out
            .viewport_output
            .values()
            .any(|v| v.repaint_delay.is_zero());
        px
    }
}

fn contents(ui: &mut egui::Ui, module: &mut usize, c: &mut ModsConfig) {
    egui::Panel::top("title").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("SSX 3 Director's Cut")
                    .size(19.0)
                    .color(ORANGE),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut c.enabled, "Mods actifs");
            });
        });
        ui.add_space(4.0);
    });
    egui::Panel::bottom("help").show(ui, |ui| {
        ui.add_space(3.0);
        ui.label(
            RichText::new(
                "Flèches ou souris : naviguer    Entrée / Croix : valider    F2, Échap, L3+R3 : fermer",
            )
            .size(11.5)
            .weak(),
        );
        ui.add_space(3.0);
    });
    egui::Panel::left("modules")
        .resizable(false)
        .exact_size(165.0)
        .show(ui, |ui| {
            ui.add_space(6.0);
            for (i, m) in MODULES.iter().enumerate() {
                let mut text = RichText::new(m.title).size(14.5);
                if m.status != Status::Active {
                    text = text.weak();
                }
                if ui.selectable_label(*module == i, text).clicked() {
                    *module = i;
                }
            }
        });
    egui::CentralPanel::default().show(ui, |ui| {
        let m = MODULES[*module];
        ui.label(RichText::new(m.title).size(18.0).strong());
        ui.label(RichText::new(m.summary).weak());
        if let Status::Planned(when) = m.status {
            ui.label(
                RichText::new(format!(
                    "Prévu ({when}) : les réglages sont enregistrés mais n'agissent pas encore."
                ))
                .color(ORANGE),
            );
        }
        ui.separator();
        ui.add_enabled_ui(c.enabled, |ui| (m.ui)(ui, c));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(o: &mut Overlay, c: &mut ModsConfig, n: usize) -> Vec<u32> {
        let (ppp, size, _) = placement(1280.0, 960.0);
        (0..n).map(|_| o.paint(c, ppp, size)).last().unwrap()
    }

    /// Every page draws, and drawing alone changes no setting.
    /// `SSX3_MODS_SNAPSHOT=<dir>` keeps the images.
    #[test]
    fn every_page_draws_without_changing_the_configuration() {
        let (_, (w, h), _) = placement(1280.0, 960.0);
        let mut o = Overlay::new();
        for (i, m) in MODULES.iter().enumerate() {
            o.module = i;
            let mut c = ModsConfig::default();
            let px = frames(&mut o, &mut c, 2);
            assert_eq!(px.len(), w * h);
            assert_eq!(c, ModsConfig::default(), "{}", m.title);
            let colours: std::collections::HashSet<u32> = px.iter().copied().collect();
            assert!(colours.len() > 50, "{}: {} colours", m.title, colours.len());
            if let Some(dir) = std::env::var_os("SSX3_MODS_SNAPSHOT") {
                let png = ssx3_core::png::encode(w as u32, h as u32, &px);
                std::fs::write(std::path::Path::new(&dir).join(format!("{i}.png")), png).unwrap();
            }
        }
    }

    /// Keys alone (so a controller too) reach and use a widget.
    #[test]
    fn arrows_and_enter_work_a_switch() {
        let mut o = Overlay::new();
        let mut c = ModsConfig::default();
        frames(&mut o, &mut c, 2);
        o.key(Key::ArrowDown); // The first widget: "Mods actifs".
        frames(&mut o, &mut c, 2);
        o.key(Key::Enter);
        frames(&mut o, &mut c, 2);
        assert!(!c.enabled);
    }

    /// With a controller alone: down twice and Cross is the second peak.
    #[test]
    fn the_start_of_free_solo_is_chosen_with_the_arrows() {
        let _one = free_solo_start::tests::alone();
        let mut o = Overlay::new();
        o.question = true;
        let mut c = ModsConfig::default();
        let px = frames(&mut o, &mut c, 2);
        if let Some(dir) = std::env::var_os("SSX3_MODS_SNAPSHOT") {
            let (_, (w, h), _) = placement(1280.0, 960.0);
            let png = ssx3_core::png::encode(w as u32, h as u32, &px);
            std::fs::write(std::path::Path::new(&dir).join("question.png"), png).unwrap();
        }
        for _ in 0..2 {
            o.key(Key::ArrowDown);
            frames(&mut o, &mut c, 2);
        }
        assert!(!o.answered);
        o.key(Key::Enter);
        frames(&mut o, &mut c, 2);
        assert!(o.answered);
        assert_eq!(free_solo_start::tests::wanted(), 15);
    }

    #[test]
    fn a_held_chord_toggles_once() {
        let mut o = Overlay::new();
        let seen: Vec<bool> = [true, true, false, true].map(|d| o.chord(d)).to_vec();
        assert_eq!(seen, [true, false, false, true]);
    }
}
