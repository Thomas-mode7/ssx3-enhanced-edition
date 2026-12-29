// SPDX-License-Identifier: MIT
//! Sharp menus: the pictures and the text of the game's 2D layers.
//!
//! The game's renderer here draws in full colour, so the dots seen in the
//! menus are not the PS2's output dithering: they can only come from the
//! pictures themselves, reduced to 16 or 256 colours for the PS2's memory.
//! They are removed from each picture as it is loaded, and the picture is
//! enlarged with smooth outlines. The game's fonts are 16-level bitmaps for
//! a 480-line image: they are enlarged with sharp outlines, or redrawn from
//! a vector font (`ui_font.rs`).
//!
//! All is computed from the player's own disc as the game loads it; a
//! picture of the player's texture pack (`textures/replace/`) goes first.

use std::sync::Mutex;

use ssx3_engine::ssx3_gfx::enhance::{self, Enhancer, Source};
use ssx3_engine::ssx3_gfx::pack::mips;
use ssx3_engine::ssx3_gfx::tex::Decoded;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev, reg};
use ssx3_game_base::font::read_font;

use super::config::{self, Lettering, ModsConfig, Smoothing, UiHd};
use super::ui_font::{self, Glyph};
use super::ui_image::{coverage, dither_step, enlarge, sharpen, undither};
use super::{HookPoint, Module, Status, at};

const PARSE_GLYPHS: u32 = 0x0039_1788;

const POINTS: &[HookPoint] = &[at(PARSE_GLYPHS, "Font_ParseGlyphs")];

pub const MODULE: Module = Module {
    title: "Interface HD",
    summary: "Images et textes des menus et du HUD.",
    status: Status::Active,
    points: POINTS,
    install,
    ui,
};

/// How many times larger a font's texture gets.
const FONT_SCALE: u32 = 4;
/// The largest side an enlarged picture may have.
const MAX_SIDE: u32 = 1024;

// What the renderer's thread is asked for, as bits (0: nothing).
const PICTURES: u32 = 1;
const ENLARGE: u32 = 2;
const SHARP: u32 = 4;
const VECTOR: u32 = 8;

fn bits(c: &UiHd, hud: bool) -> u32 {
    if !hud {
        return match c.smoothing {
            Smoothing::Everywhere => PICTURES,
            _ => 0,
        };
    }
    let pictures = match c.smoothing {
        Smoothing::Off => 0,
        _ => PICTURES | ENLARGE,
    };
    pictures
        | match c.lettering {
            Lettering::Off => 0,
            Lettering::Sharp => SHARP,
            Lettering::Vector => VECTOR,
        }
}

fn settings(hud: bool) -> u32 {
    config::active(|c| bits(&c.ui_hd, hud)).unwrap_or(0)
}

/// The glyphs of the fonts the game has loaded, by their texture's TexInfo.
static FONTS: Mutex<Vec<(u32, Vec<Glyph>)>> = Mutex::new(Vec::new());

fn fonts<R>(f: impl FnOnce(&mut Vec<(u32, Vec<Glyph>)>) -> R) -> R {
    f(&mut FONTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `SSX3_UI_DUMP=<dir>`: keep each picture of the 2D layers there as the
/// game has it (its name, size and contents' hash make the file's name), and
/// a line in `index.tsv` with its format and dithering step (- for none).
/// These are game data: never commit or share them.
fn keep(source: &Source, d: &Decoded) {
    use std::io::Write;
    let Some(dir) = ssx3_core::config::var_os("SSX3_UI_DUMP").map(std::path::PathBuf::from) else {
        return;
    };
    let hash = d.rgba.iter().fold(0x811c_9dc5u32, |h, p| {
        (h ^ p).wrapping_mul(0x0100_0193).rotate_left(5)
    });
    let name: String = source
        .name
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' => *b as char,
            _ => '_',
        })
        .collect();
    let file = format!("{name}-{}x{}-{hash:08x}.png", d.width, d.height);
    let path = dir.join(&file);
    if path.exists() {
        return;
    }
    // (GS alpha: 0x80 is opaque.)
    let px: Vec<u32> = d
        .rgba
        .iter()
        .map(|p| (p & 0x00ff_ffff) | ((p >> 24) * 2).min(255) << 24)
        .collect();
    let step = dither_step(d).map_or("-".into(), |s| s.to_string());
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, ssx3_core::png::encode(d.width, d.height, &px)))
        .and_then(|()| {
            let index = dir.join("index.tsv");
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(index)?;
            writeln!(f, "{file}\t{:#x}\t{step}", source.format)
        });
    if let Err(e) = written {
        eprintln!("[mods] {}: {e}", path.display());
    }
}

fn run(source: &Source, d: &Decoded, settings: u32) -> Option<Vec<Decoded>> {
    if source.hud {
        keep(source, d);
    }
    if source.name.starts_with(b"font:") {
        if settings & (SHARP | VECTOR) == 0 {
            return None;
        }
        let glyphs = (settings & VECTOR != 0)
            .then(|| fonts(|f| f.iter().find(|f| f.0 == source.info).map(|f| f.1.clone())))
            .flatten();
        return Some(mips(font(d, glyphs.as_deref())));
    }
    // (Palette and 16-bit textures; full-colour ones have no dithering.)
    if settings & PICTURES == 0 {
        return None;
    }
    let clean = match source.format {
        2 | 9 | 10 | 0xb | 0xc => undither(d),
        _ => None,
    };
    if settings & ENLARGE == 0 {
        return clean.map(|c| vec![c]);
    }
    let k = match MAX_SIDE / d.width.max(d.height).max(1) {
        0 | 1 => return clean.map(|c| vec![c]),
        2 | 3 => 2,
        _ => 4,
    };
    Some(mips(enlarge(clean.as_ref().unwrap_or(d), k)))
}

/// A font's texture: one colour, the lettering in its alpha.
fn font(d: &Decoded, glyphs: Option<&[Glyph]>) -> Decoded {
    let (w, k) = (d.width as usize, FONT_SCALE as usize);
    let cover = coverage(d);
    let mut large = sharpen(&cover, w, k);
    if let Some(glyphs) = glyphs {
        let (drawn, weight) = ui_font::redraw(&cover, w, &mut large, k, glyphs);
        eprintln!(
            "[mods] font: {drawn} of {} glyphs redrawn, weight {weight}",
            glyphs.len()
        );
    }
    let colour = d.rgba.first().map_or(0x0080_8080, |p| p & 0x00ff_ffff);
    Decoded {
        width: d.width * FONT_SCALE,
        height: d.height * FONT_SCALE,
        rgba: large
            .iter()
            .map(|a| colour | ((a.min(1.0) * 128.0 + 0.5) as u32) << 24)
            .collect(),
    }
}

/// The graphics manager's address, from the game's `gp`; its TexMan; the
/// TexMan's table of TexInfos.
const GP_GFX: u32 = 0x2a90;
const GFX_TEXMAN: u32 = 0x18f4;
const TEXMAN_TABLE: u32 = 8;

static PREV_PARSE: Prev = Prev::new();

/// The game has loaded a font: note where its glyphs are.
fn parse_glyphs(c: &mut Cpu) {
    let font = c.g[reg::A0][0] as u32;
    let gp = c.g[reg::GP][0] as u32;
    let ra = c.g[reg::RA][0] as u32;
    PREV_PARSE.call(c);
    if c.pc != ra {
        return;
    }
    let (id, table, n) = read_font(c, font, |f| (f.texture_id, f.glyphs, f.num_glyphs));
    if !(0..2000).contains(&id) || !(1..4096).contains(&n) {
        return;
    }
    let gfx = c.bus.read32(gp.wrapping_add(GP_GFX));
    let texman = c.bus.read32(gfx.wrapping_add(GFX_TEXMAN));
    let info = c
        .bus
        .read32(texman.wrapping_add(TEXMAN_TABLE + 4 * id as u32));
    let glyphs = (0..n as u32)
        .map(|i| {
            let g = table.wrapping_add(12 * i);
            Glyph {
                code: c.bus.read16(g),
                w: c.bus.read8(g + 2) as usize,
                h: c.bus.read8(g + 3) as usize,
                x: c.bus.read16(g + 4) as usize,
                y: c.bus.read16(g + 6) as usize,
            }
        })
        .collect();
    fonts(|f| {
        f.retain(|f| f.0 != info);
        f.push((info, glyphs));
    });
}

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    enhance::set_enhancer(Enhancer { settings, run });
    h.chain(PARSE_GLYPHS, parse_glyphs, &PREV_PARSE)
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let u = &mut c.ui_hd;
    ui.strong("Images");
    ui.horizontal(|ui| {
        for (v, name) in [
            (Smoothing::Off, "Legacy"),
            (Smoothing::Menus, "New : menus et HUD"),
            (Smoothing::Everywhere, "New : tout le jeu"),
        ] {
            ui.selectable_value(&mut u.smoothing, v, name);
        }
    });
    ui.label("Retire le tramage (points) des images et adoucit leurs contours.");
    ui.add_space(4.0);
    ui.strong("Textes");
    ui.horizontal(|ui| {
        for (v, name) in [
            (Lettering::Off, "Legacy"),
            (Lettering::Sharp, "New : d'origine, nets"),
            (Lettering::Vector, "New : vectoriels"),
        ] {
            ui.selectable_value(&mut u.lettering, v, name);
        }
    });
    ui.label("Vectoriels : redessinés avec la police libre Orbitron.");
}

#[cfg(test)]
mod tests {
    use super::super::ui_image::tests::ordered;
    use super::*;

    fn source(name: &[u8; 8], format: u32) -> Source {
        Source {
            info: 0x10,
            name: *name,
            format,
            hud: true,
        }
    }

    #[test]
    fn legacy_asks_for_nothing() {
        let legacy = UiHd {
            smoothing: Smoothing::Off,
            lettering: Lettering::Off,
        };
        assert_eq!((bits(&legacy, true), bits(&legacy, false)), (0, 0));
        // By default the 3D image is as it was.
        assert_eq!(bits(&UiHd::default(), false), 0);
        assert_ne!(bits(&UiHd::default(), true), 0);
    }

    #[test]
    fn pictures_and_fonts_take_their_own_settings() {
        let d = ordered(16.0);
        let (picture, lettering) = (source(b"back\0\0\0\0", 9), source(b"font:fe\0", 0xb));
        assert!(run(&picture, &d, SHARP).is_none());
        assert!(run(&lettering, &d, PICTURES | ENLARGE).is_none());
        let world = run(&picture, &d, PICTURES).unwrap();
        assert_eq!((world.len(), world[0].width), (1, d.width));
        let menu = run(&picture, &d, PICTURES | ENLARGE).unwrap();
        assert_eq!(menu[0].width, 4 * d.width);
        assert_eq!(menu.last().unwrap().width, 1);
    }

    /// `SSX3_MODS_SNAPSHOT=<dir>` keeps before and after pictures (made up,
    /// not the game's), at the same size.
    #[test]
    fn before_and_after() {
        let codes: Vec<u16> = (0x30..0x5b).chain(0x61..0x7b).collect();
        let (cover, w, glyphs) = ui_font::tests::sheet(20, 600, &codes);
        let sheet = Decoded {
            width: w as u32,
            height: (cover.len() / w) as u32,
            rgba: cover
                .iter()
                .map(|a| 0x0080_8080 | (((a * 15.0).round() * 128.0 / 15.0) as u32) << 24)
                .collect(),
        };
        let large = font(&sheet, Some(&glyphs));
        assert_eq!(large.width, sheet.width * FONT_SCALE);
        assert!(large.rgba.iter().all(|p| p & 0xff_ffff == 0x80_8080));
        let Some(dir) = std::env::var_os("SSX3_MODS_SNAPSHOT") else {
            return;
        };
        let save = |name: &str, d: &Decoded| {
            let png = ssx3_core::png::encode(d.width, d.height, &d.rgba);
            std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
        };
        let ink = |d: &Decoded| Decoded {
            width: d.width,
            height: d.height,
            rgba: d
                .rgba
                .iter()
                .map(|p| 0xff00_0000 | ((p >> 24).min(127) * 0x02_0202))
                .collect(),
        };
        save("font-before.png", &ink(&sheet));
        save("font-sharp.png", &ink(&font(&sheet, None)));
        save("font-vector.png", &ink(&large));
        let d = ordered(24.0);
        save("picture-before.png", &d);
        let after = run(&source(b"back\0\0\0\0", 9), &d, PICTURES | ENLARGE).unwrap();
        save("picture-after.png", &after[0]);
    }
}
