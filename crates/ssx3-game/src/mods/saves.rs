//! Save and load in the pause menu, to a file of our own: the memory card is
//! never touched. Details: `docs/mods/smoothness.md`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use ssx3_core::platform_paths::memory_card;
use ssx3_ee_rt::Cpu;
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_plugin::hooks::Prev;

use super::{enabled, keep_call, wrap};

/// `0`: the save and load keys do nothing.
pub const QUICK_SAVE: &str = "SSX3_QUICK_SAVE";

/// `GameModule_UpdatePauseAndUI(game)`: once per frame, paused or not.
const UPDATE_PAUSE_AND_UI: u32 = 0x0024_4b48;
/// `GameUI_IsPauseMenuOpen()`.
const IS_PAUSE_MENU_OPEN: u32 = 0x0020_cba0;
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
pub enum Request {
    Save = 1,
    Load = 2,
}

static REQUEST: AtomicU8 = AtomicU8::new(0);
static UPDATE: Prev = Prev::new();

pub fn install() {
    wrap(UPDATE_PAUSE_AND_UI, update_pause_and_ui, &UPDATE);
}

/// Ask for a save or a load; dropped unless the pause menu is open.
pub fn request(r: Request) {
    REQUEST.store(r as u8, Ordering::Relaxed);
}

fn take_request() -> Option<Request> {
    match REQUEST.swap(0, Ordering::Relaxed) {
        1 => Some(Request::Save),
        2 => Some(Request::Load),
        _ => None,
    }
}

fn update_pause_and_ui(c: &mut Cpu) {
    if let Some(r) = take_request()
        && enabled(QUICK_SAVE)
    {
        let Ok(result) = keep_call(c, |c| serve(c, r)) else {
            return;
        };
        match result {
            Ok(()) => eprintln!("[quick save] {r:?} done"),
            Err(e) => eprintln!("[quick save] {r:?} failed: {e}"),
        }
    }
    UPDATE.call(c);
}

fn serve(c: &mut Cpu, r: Request) -> Result<io::Result<()>, Unwound> {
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
            UPDATE_PAUSE_AND_UI,
            IS_PAUSE_MENU_OPEN,
            SAVE_INSTANCE,
            BUILD_PROFILE,
            LOAD_PROFILE,
            FREE_SAVE_BUFFER,
            NEW,
            DELETE,
        ] {
            assert!(ssx3_ee::get_override(f).is_some(), "{f:#x}");
        }
        let mut c = crate::difftest::fresh();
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
}
