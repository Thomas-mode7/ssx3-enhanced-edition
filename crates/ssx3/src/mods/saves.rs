// SPDX-License-Identifier: MIT
//! Save (F5) and load (F9) in the pause menu, to a file of our own: the memory
//! card is never touched. Details: `docs/mods/smoothness.md`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use ssx3_core::platform_paths::memory_card;
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::race::ai::Ai;
use ssx3_game_base::race::game_module::GameModule;
use winit::event::{ElementState, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use super::config::{self, ModsConfig};
use super::controls::keep_call;
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Sauvegarde rapide",
    summary: "Sauvegarder et charger la carrière depuis le menu pause.",
    status: Status::Active,
    points: &[at(GAME_UPDATE, "GameModule_Update")],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    ui.checkbox(
        &mut c.saves.quick_save,
        "F5 sauvegarde, F9 charge (menu pause ouvert)",
    );
    ui.label(egui::RichText::new("F9 : seulement en balade libre, hors épreuve et défi.").weak());
}

/// `GameModule_Update(game)`: once per frame, paused or not. (It holds its own
/// copy of `GameModule_UpdatePauseAndUI` 0x244b48, which nothing calls.)
const GAME_UPDATE: u32 = 0x0023_06b8;
/// `GameUI_IsPauseMenuOpen()`.
pub(super) const IS_PAUSE_MENU_OPEN: u32 = 0x0020_cba0;
/// `WScriptMan_GetCurrentMission(man)`: the challenge in progress, or 0.
const GET_CURRENT_MISSION: u32 = 0x0030_aeb8;
/// `Ai::state` in free ride (the event states follow it).
const FREE_RIDE: i32 = 2;
/// `BESaveInt_GetInstance()`, `..._BuildProfileSave(save, player)`,
/// `..._LoadProfileSave(save, data, player)`, `..._FreeSaveBuffer(save)`.
const SAVE_INSTANCE: u32 = 0x0015_2638;
const BUILD_PROFILE: u32 = 0x0015_2950;
const LOAD_PROFILE: u32 = 0x0015_2de0;
const FREE_SAVE_BUFFER: u32 = 0x0015_2700;
/// `operator new(size, name, flags)` and `operator delete(p)`.
const NEW: u32 = 0x0031_7e30;
const DELETE: u32 = 0x0031_7e50;
const BUFFER_NAME: u32 = 0x0045_a7f0;
const NEW_FLAGS: u32 = 0x100;

/// The size of a profile save, checksum included.
const PROFILE_SIZE: usize = 0x9b61;
/// The first player's profile.
const PLAYER: u32 = 0;

/// What the front end asked for; done at the next frame of the pause menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Request {
    Save = 1,
    Load = 2,
}

static REQUEST: AtomicU8 = AtomicU8::new(0);
static UPDATE: Prev = Prev::new();

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(GAME_UPDATE, game_update, &UPDATE)
}

/// F5 and F9; the game still sees the key.
pub fn window_event(event: &WindowEvent) {
    if let WindowEvent::KeyboardInput { event, .. } = event
        && event.state == ElementState::Pressed
        && !event.repeat
    {
        match event.physical_key {
            PhysicalKey::Code(KeyCode::F5) => request(Request::Save),
            PhysicalKey::Code(KeyCode::F9) => request(Request::Load),
            _ => {}
        }
    }
}

/// Ask for a save or a load; refused unless the pause menu is open.
fn request(r: Request) {
    REQUEST.store(r as u8, Ordering::Relaxed);
}

fn take_request() -> Option<Request> {
    match REQUEST.swap(0, Ordering::Relaxed) {
        1 => Some(Request::Save),
        2 => Some(Request::Load),
        _ => None,
    }
}

fn game_update(c: &mut Cpu) {
    if let Some(r) = take_request()
        && config::active(|c| c.saves.quick_save).unwrap_or(false)
    {
        let game = c.g[A0][0] as u32;
        let Ok(result) = keep_call(c, |c| serve(c, game, r)) else {
            return;
        };
        match result {
            Ok(()) => eprintln!("[quick save] {r:?} done"),
            Err(e) => eprintln!("[quick save] {r:?} failed: {e}"),
        }
    }
    UPDATE.call(c);
}

fn serve(c: &mut Cpu, game: u32, r: Request) -> Result<io::Result<()>, Unwound> {
    if gcall(c, IS_PAUSE_MENU_OPEN, [])? == 0 {
        return Ok(Err(io::Error::other("open the pause menu first")));
    }
    let path = save_path();
    match r {
        Request::Save => {
            let data = profile(c)?;
            Ok(write_save(&path, &data))
        }
        Request::Load => {
            if !in_free_ride(c, game)? {
                return Ok(Err(io::Error::other("not during an event or a challenge")));
            }
            let data = match read_save(&path) {
                Ok(data) => data,
                Err(e) => return Ok(Err(e)),
            };
            // The career about to be replaced is kept beside the save.
            let current = profile(c)?;
            if let Err(e) = write_save(&path.with_extension("before-load"), &current) {
                return Ok(Err(e));
            }
            load_profile(c, &data)
        }
    }
}

/// No event and no challenge in progress: the career may be replaced.
pub(super) fn in_free_ride(c: &mut Cpu, game: u32) -> Result<bool, Unwound> {
    let (ai, scripts) = c.read_object::<GameModule, _>(game, |g| (g.ai, g.wscript_man));
    if c.read_object::<Ai, _>(ai, |a| a.state) != FREE_RIDE {
        return Ok(false);
    }
    Ok(gcall(c, GET_CURRENT_MISSION, [scripts])? == 0)
}

/// The current career, as the game writes it to a memory card.
fn profile(c: &mut Cpu) -> Result<Vec<u8>, Unwound> {
    let save = gcall(c, SAVE_INSTANCE, [])?;
    let at = gcall(c, BUILD_PROFILE, [save, PLAYER])?;
    let data = c.bus.read_bytes(at, PROFILE_SIZE);
    gcall(c, FREE_SAVE_BUFFER, [save])?;
    Ok(data)
}

/// Hand `data` to the game, which refuses it when its checksum is wrong.
fn load_profile(c: &mut Cpu, data: &[u8]) -> Result<io::Result<()>, Unwound> {
    let save = gcall(c, SAVE_INSTANCE, [])?;
    let at = gcall(c, NEW, [PROFILE_SIZE as u32, BUFFER_NAME, NEW_FLAGS])?;
    if at == 0 {
        return Ok(Err(io::Error::other("no game memory left")));
    }
    c.bus.write_bytes(at, data);
    let ok = gcall(c, LOAD_PROFILE, [save, at, PLAYER])? != 0;
    gcall(c, DELETE, [at])?;
    Ok(if ok {
        Ok(())
    } else {
        Err(io::Error::other("damaged save"))
    })
}

/// Beside the memory card.
fn save_path() -> PathBuf {
    let card = memory_card();
    let folder = card.parent().filter(|p| !p.as_os_str().is_empty());
    folder
        .unwrap_or(Path::new("saves"))
        .join("quick-save.profile")
}

fn read_save(path: &Path) -> io::Result<Vec<u8>> {
    let data = std::fs::read(path)?;
    if data.len() != PROFILE_SIZE {
        return Err(io::Error::other("not a quick save"));
    }
    Ok(data)
}

/// Written whole beside the target, then renamed: a crash never leaves half a save.
fn write_save(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let partial = path.with_extension("partial");
    std::fs::write(&partial, data)?;
    std::fs::rename(&partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::Slots;
    use ssx3_game_base::difftest::{DATA, GAME_GP, fresh};
    use ssx3_game_base::wscript_state::with_wscript_man;

    #[test]
    fn a_save_reads_back_and_other_files_are_refused() {
        let folder = std::env::temp_dir().join(format!("ssx3-quick-save-{}", std::process::id()));
        let path = folder.join("quick-save.profile");
        assert!(read_save(&path).is_err(), "no save yet");
        let data: Vec<u8> = (0..PROFILE_SIZE).map(|i| i as u8).collect();
        write_save(&path, &data).unwrap();
        assert_eq!(read_save(&path).unwrap(), data);
        let newer = vec![7; PROFILE_SIZE];
        write_save(&path, &newer).unwrap();
        assert_eq!(read_save(&path).unwrap(), newer, "replaced");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::write(&path, [1, 2, 3]).unwrap();
        assert!(read_save(&path).is_err(), "wrong size");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn every_game_function_used_is_installed() {
        for f in [
            GAME_UPDATE,
            IS_PAUSE_MENU_OPEN,
            SAVE_INSTANCE,
            BUILD_PROFILE,
            LOAD_PROFILE,
            FREE_SAVE_BUFFER,
            NEW,
            DELETE,
            GET_CURRENT_MISSION,
        ] {
            let slot = ssx3_game::plugin_host::GameSlots.get(f);
            assert!(slot.is_some(), "{f:#x}");
        }
        let mut c = fresh();
        let size = gcall(&mut c, 0x0015_2ba8, []).ok();
        assert_eq!(size, Some(PROFILE_SIZE as u32), "the game's own size");
    }

    #[test]
    fn a_request_is_served_once_and_the_last_one_wins() {
        request(Request::Save);
        request(Request::Load);
        assert_eq!(take_request(), Some(Request::Load));
        assert_eq!(take_request(), None);
    }

    #[test]
    fn a_load_is_only_for_free_ride() {
        const GAME: u32 = DATA + 0x1000;
        const AI: u32 = DATA + 0x2000;
        const SCRIPTS: u32 = DATA + 0x3000;
        const PROCESS: u32 = DATA + 0x5000;
        const VTABLE: u32 = DATA + 0x6000;
        /// `WScriptMission_IsMission`.
        const IS_MISSION: u32 = 0x0030_d480;
        let allowed = |state: i32, challenge: bool| {
            let mut c = fresh();
            c.g[GP][0] = GAME_GP as u64;
            c.bus.write32(GAME + 0x0c, AI);
            c.bus.write32(GAME + 0x30, SCRIPTS);
            c.bus.write32(AI, state as u32);
            if challenge {
                with_wscript_man(&mut c, SCRIPTS, |m| m.current_process = PROCESS);
                c.bus.write32(PROCESS + 0x5c, VTABLE);
                c.bus.write32(VTABLE + 0x1c, IS_MISSION);
            }
            in_free_ride(&mut c, GAME).ok()
        };
        assert_eq!(allowed(FREE_RIDE, false), Some(true));
        assert_eq!(allowed(FREE_RIDE, true), Some(false), "a challenge");
        for event in [3, 4, 5, 6] {
            assert_eq!(allowed(event, false), Some(false), "race state {event}");
        }
    }
}
