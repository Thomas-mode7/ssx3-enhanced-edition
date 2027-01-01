// SPDX-License-Identifier: MIT
//! Controller vibration, as on the PS2: the game still computes the two motors
//! of the DualShock 2, and nothing passed them on. Details: `docs/mods/rumble.md`.
//!
//! gilrs drives the controllers it can (Xbox type on Windows, all on Linux).
//! On Windows it cannot drive PS4 and PS5 controllers: [`sony`] writes to them.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{GamepadId, Gilrs};
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};

use super::config::{self, ModsConfig};
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Vibrations",
    summary: "Les vibrations de la manette, comme sur PS2.",
    status: Status::Active,
    points: &[at(SET_ACT_DIRECT, "scePadSetActDirect")],
    install,
    ui,
};

/// `scePadSetActDirect(port, slot, data)`: byte 0 of `data` switches the small
/// motor, byte 1 is the strength of the large one.
const SET_ACT_DIRECT: u32 = 0x0040_0190;
const PORTS: usize = 2;
const TEST: Duration = Duration::from_millis(600);

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    ui.checkbox(&mut c.rumble.enabled, "Vibrations de la manette");
    if ui.button("Tester la vibration").clicked() {
        DRIVER.with_borrow_mut(|d| d.test_until = Some(Instant::now() + TEST));
    }
    ui.label(
        egui::RichText::new("PS4 et PS5 sous Windows : câble USB seulement pour l'instant.").weak(),
    );
}

/// The two motors of a controller, 0 to 255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Motors {
    /// The light, fast one.
    small: u8,
    /// The heavy, slow one.
    large: u8,
}

impl Motors {
    const OFF: Motors = Motors { small: 0, large: 0 };
}

/// What the game last asked for, by port (large motor in the high byte).
static ASKED: [AtomicU16; PORTS] = [const { AtomicU16::new(0) }; PORTS];
static ACT_DIRECT: Prev = Prev::new();

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(SET_ACT_DIRECT, set_act_direct, &ACT_DIRECT)
}

fn set_act_direct(c: &mut Cpu) {
    let (port, slot, data) = (c.g[A0][0] as usize, c.g[A1][0] as u32, c.g[A2][0] as u32);
    if port < PORTS && slot == 0 {
        // The small motor is only on or off.
        let small = if c.bus.read8(data) & 1 != 0 { 0xff } else { 0 };
        let large = c.bus.read8(data.wrapping_add(1));
        ASKED[port].store(u16::from_be_bytes([large, small]), Ordering::Relaxed);
    }
    ACT_DIRECT.call(c);
}

fn asked(port: usize) -> Motors {
    let [large, small] = ASKED[port].load(Ordering::Relaxed).to_be_bytes();
    Motors { small, large }
}

/// A gilrs effect being played on a controller.
struct Playing {
    id: GamepadId,
    motors: Motors,
    /// Dropping it ends it. `None`: refused by the controller.
    _effect: Option<Effect>,
}

#[derive(Default)]
struct Driver {
    playing: [Option<Playing>; PORTS],
    test_until: Option<Instant>,
    #[cfg(windows)]
    sony: sony::Sender,
}

thread_local! {
    /// The window's thread owns it, as it owns gilrs.
    static DRIVER: RefCell<Driver> = RefCell::default();
}

/// Bring the controllers to what the game asks for; `playing` is false while
/// the game is paused by a menu of ours, hidden or closing.
pub fn drive(gilrs: Option<&mut Gilrs>, playing: bool) {
    let on = playing && config::active(|c| c.rumble.enabled).unwrap_or(false);
    if let Some(g) = gilrs {
        DRIVER.with_borrow_mut(|d| d.drive(g, on));
    }
}

/// Stop every motor before the program ends.
pub fn stop(gilrs: Option<&mut Gilrs>) {
    drive(gilrs, false);
    #[cfg(windows)]
    DRIVER.with_borrow_mut(|d| d.sony.finish());
    // Lets the thread of gilrs (one round every 50 ms) stop its own.
    #[cfg(not(windows))]
    std::thread::sleep(Duration::from_millis(100));
}

impl Driver {
    fn drive(&mut self, g: &mut Gilrs, on: bool) {
        let testing = self.test_until.is_some_and(|t| Instant::now() < t);
        // Same controllers, same order as the pads (`App::update_pad`).
        let pads: Vec<_> = g
            .gamepads()
            .take(PORTS)
            .map(|(id, p)| (id, p.is_ff_supported(), p.vendor_id(), p.product_id()))
            .collect();
        #[cfg(windows)]
        let mut wanted = [None; PORTS];
        for port in 0..PORTS {
            let motors = if testing && port == 0 {
                Motors {
                    small: 0xff,
                    large: 0xff,
                }
            } else if on {
                asked(port)
            } else {
                Motors::OFF
            };
            match pads.get(port) {
                Some(&(id, true, ..)) => self.play(g, port, id, motors),
                #[cfg(windows)]
                Some(&(_, false, Some(sony::VENDOR), Some(product))) => {
                    let before = pads[..port]
                        .iter()
                        .filter(|p| (p.2, p.3) == (Some(sony::VENDOR), Some(product)));
                    wanted[port] = Some(sony::Wanted {
                        product,
                        nth: before.count(),
                        motors,
                    });
                    self.playing[port] = None;
                }
                _ => self.playing[port] = None,
            }
        }
        #[cfg(windows)]
        self.sony.send(wanted);
    }

    fn play(&mut self, g: &mut Gilrs, port: usize, id: GamepadId, motors: Motors) {
        if let Some(p) = &self.playing[port]
            && (p.id, p.motors) == (id, motors)
        {
            return;
        }
        self.playing[port] = None;
        if motors == Motors::OFF {
            return;
        }
        let effect = |kind| BaseEffect {
            kind,
            scheduling: Replay {
                play_for: Ticks::from_ms(1000),
                ..Default::default()
            },
            ..Default::default()
        };
        let wide = |v: u8| u16::from(v) * 0x101;
        let effect = EffectBuilder::new()
            .add_effect(effect(BaseEffectType::Strong {
                magnitude: wide(motors.large),
            }))
            .add_effect(effect(BaseEffectType::Weak {
                magnitude: wide(motors.small),
            }))
            .gamepads(&[id])
            .finish(g)
            .and_then(|e| e.play().map(|()| e));
        self.playing[port] = Some(Playing {
            id,
            motors,
            _effect: effect
                .inspect_err(|e| eprintln!("[rumble] controller {}: {e}", port + 1))
                .ok(),
        });
    }
}

/// PS4 and PS5 controllers over USB, by their HID output reports.
#[cfg(any(windows, test))]
mod sony {
    use super::Motors;

    const PS4: [u16; 3] = [0x05c4, 0x09cc, 0x0ba0];
    const PS5: u16 = 0x0ce6;
    const PS5_EDGE: u16 = 0x0df2;

    /// The report that sets the motors and nothing else (USB), laid out as in
    /// Linux's `hid-playstation.c`. `None`: not a controller we know.
    pub fn usb_report(product: u16, m: Motors) -> Option<Vec<u8>> {
        if PS4.contains(&product) {
            let mut r = vec![0; 32];
            r[0] = 0x05;
            r[1] = 0x01; // the motors only: the light bar stays
            r[4] = m.small;
            r[5] = m.large;
            return Some(r);
        }
        let edge = product == PS5_EDGE;
        if product != PS5 && !edge {
            return None;
        }
        let mut r = vec![0; 63];
        r[0] = 0x02;
        r[1] = 0x02; // motors instead of audio haptics
        if edge {
            r[39] = 0x04; // the newer way, the only one it has
        } else {
            r[1] |= 0x01;
        }
        r[3] = m.small;
        r[4] = m.large;
        Some(r)
    }

    #[cfg(windows)]
    pub use worker::{Sender, VENDOR, Wanted};

    /// Finding and writing to a device can take a while: a thread of its own.
    #[cfg(windows)]
    mod worker {
        use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
        use std::time::{Duration, Instant};

        use hidapi::{BusType, HidApi, HidDevice};

        use super::super::{Motors, PORTS};
        use super::usb_report;

        pub const VENDOR: u16 = 0x054c;
        /// Generic desktop, game pad: the controller's own collection.
        const GAME_PAD: (u16, u16) = (1, 5);
        /// Repeated while a motor runs, as the controller stops by itself.
        const REPEAT: Duration = Duration::from_secs(1);
        const RETRY: Duration = Duration::from_secs(3);
        /// The window stopped answering: stop the motors.
        const SILENCE: Duration = Duration::from_millis(500);
        const REFRESH: Duration = Duration::from_millis(100);

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Wanted {
            pub product: u16,
            /// Among the controllers of the same model.
            pub nth: usize,
            pub motors: Motors,
        }

        type Ports = [Option<Wanted>; PORTS];

        /// The window's end. The thread starts with the first controller.
        #[derive(Default)]
        pub struct Sender {
            thread: Option<(mpsc::Sender<Ports>, std::thread::JoinHandle<()>)>,
            last: Option<(Ports, Instant)>,
        }

        impl Sender {
            pub fn send(&mut self, ports: Ports) {
                if self.thread.is_none() && ports.iter().all(Option::is_none) {
                    return;
                }
                if let Some((sent, when)) = &self.last
                    && *sent == ports
                    && when.elapsed() < REFRESH
                {
                    return;
                }
                let (tx, _) = self.thread.get_or_insert_with(|| {
                    let (tx, rx) = mpsc::channel();
                    (tx, std::thread::spawn(move || run(rx)))
                });
                let _ = tx.send(ports);
                self.last = Some((ports, Instant::now()));
            }

            /// Stop the motors and wait for it.
            pub fn finish(&mut self) {
                if let Some((tx, thread)) = self.thread.take() {
                    drop(tx);
                    let _ = thread.join();
                }
            }
        }

        #[derive(Default)]
        struct Port {
            /// The controller it is for: product, and which one of them.
            of: Option<(u16, usize)>,
            device: Option<HidDevice>,
            sent: Motors,
            sent_at: Option<Instant>,
            tried_at: Option<Instant>,
        }

        fn run(rx: Receiver<Ports>) {
            let mut ports: [Port; PORTS] = Default::default();
            let mut wanted: Ports = [None; PORTS];
            let mut heard = Instant::now();
            loop {
                match rx.recv_timeout(REFRESH) {
                    Ok(w) => {
                        wanted = rx.try_iter().last().unwrap_or(w);
                        heard = Instant::now();
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if heard.elapsed() > SILENCE {
                    for w in wanted.iter_mut().flatten() {
                        w.motors = Motors::OFF;
                    }
                }
                for (port, w) in ports.iter_mut().zip(wanted) {
                    port.update(w);
                }
            }
            for port in &mut ports {
                port.update(None);
            }
        }

        impl Port {
            fn update(&mut self, wanted: Option<Wanted>) {
                let of = wanted.map(|w| (w.product, w.nth));
                if self.of != of {
                    if let Some((product, _)) = self.of {
                        self.write(product, Motors::OFF);
                    }
                    *self = Port {
                        of,
                        ..Default::default()
                    };
                }
                let Some(w) = wanted else { return };
                if self.device.is_none() {
                    let wait = self.tried_at.is_some_and(|t| t.elapsed() < RETRY);
                    if w.motors == Motors::OFF || wait {
                        return;
                    }
                    self.tried_at = Some(Instant::now());
                    match open(w.product, w.nth) {
                        Ok(d) => self.device = Some(d),
                        Err(e) => return eprintln!("[rumble] {:04x}: {e}", w.product),
                    }
                }
                let again =
                    w.motors != Motors::OFF && self.sent_at.is_some_and(|t| t.elapsed() > REPEAT);
                if w.motors != self.sent || again {
                    self.write(w.product, w.motors);
                }
            }

            fn write(&mut self, product: u16, motors: Motors) {
                let (Some(d), Some(report)) = (&self.device, usb_report(product, motors)) else {
                    return;
                };
                match d.write(&report) {
                    Ok(_) => {
                        self.sent = motors;
                        self.sent_at = Some(Instant::now());
                    }
                    // Unplugged, most likely: look for it again later.
                    Err(e) => {
                        eprintln!("[rumble] {product:04x}: {e}");
                        self.device = None;
                        self.sent = Motors::OFF;
                    }
                }
            }
        }

        fn open(product: u16, nth: usize) -> Result<HidDevice, String> {
            let api = HidApi::new().map_err(|e| e.to_string())?;
            let info = api
                .device_list()
                .filter(|d| (d.vendor_id(), d.product_id()) == (VENDOR, product))
                .filter(|d| (d.usage_page(), d.usage()) == GAME_PAD)
                .nth(nth)
                .ok_or("controller not found")?;
            // Over Bluetooth, the first report we send switches the controller
            // to another input format, which gilrs cannot read.
            if !matches!(info.bus_type(), BusType::Usb) {
                return Err("vibration needs the USB cable".into());
            }
            let device = info.open_device(&api).map_err(|e| e.to_string())?;
            eprintln!("[rumble] controller {product:04x} opened");
            Ok(device)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    fn stands_for_the_game(c: &mut Cpu) {
        c.pc = c.g[RA][0] as u32;
    }

    fn game_sets(port: u32, slot: u32, data: [u8; 2]) {
        ACT_DIRECT.set_for_host(stands_for_the_game);
        let mut c = fresh();
        c.bus.write8(DATA, data[0]);
        c.bus.write8(DATA + 1, data[1]);
        for (r, v) in [(A0, port), (A1, slot), (A2, DATA), (RA, BACK)] {
            c.g[r][0] = v as u64;
        }
        c.pc = SET_ACT_DIRECT;
        set_act_direct(&mut c);
        assert_eq!(c.pc, BACK);
    }

    #[test]
    fn the_games_motors_are_kept_by_port() {
        game_sets(0, 0, [1, 180]);
        game_sets(1, 0, [0, 50]);
        // Another slot or port is no controller of ours.
        game_sets(0, 1, [0, 1]);
        game_sets(2, 0, [0, 1]);
        let motors = |small, large| Motors { small, large };
        assert_eq!(asked(0), motors(255, 180));
        assert_eq!(asked(1), motors(0, 50));
        game_sets(0, 0, [0, 0]);
        assert_eq!(asked(0), Motors::OFF);
    }

    #[test]
    fn reports_set_the_motors_and_leave_the_rest() {
        let m = Motors {
            small: 0x11,
            large: 0x22,
        };
        let set = |product| -> (usize, Vec<(usize, u8)>) {
            let r = sony::usb_report(product, m).unwrap();
            let set = r.iter().copied().enumerate().filter(|b| b.1 != 0);
            (r.len(), set.collect())
        };
        let ps4 = (32, vec![(0, 5), (1, 1), (4, 0x11), (5, 0x22)]);
        assert_eq!(set(0x09cc), ps4);
        assert_eq!(set(0x05c4), ps4);
        let ps5 = vec![(0, 2), (1, 3), (3, 0x11), (4, 0x22)];
        assert_eq!(set(0x0ce6), (63, ps5));
        let edge = vec![(0, 2), (1, 2), (3, 0x11), (4, 0x22), (39, 4)];
        assert_eq!(set(0x0df2), (63, edge));
        assert!(sony::usb_report(0x028e, m).is_none());
    }
}
