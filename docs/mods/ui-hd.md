# Menus and fonts (from the code)

## The dots in the menus
- Not the PS2's output dithering. The game does set the GS's dither matrix (`PS2GraphicsMan_SetDitherMatrix` 0x37c198), but the renderer here (`ssx3-gfx`) draws in 8 bits per channel and never applies it.
- So they can only come from the pictures: 4-bit and 8-bit palette textures (TexInfo formats 9, 10, 0xb, 0xc), dithered when they were reduced to 16 or 256 colours. **To confirm on the real pictures** (`SSX3_UI_DUMP`, below). Movies are not textures and are not treated.
- The textures of the slope have the same formats, so the same dots are likely there: "Everywhere" treats them too, off by default.

## What `ui_hd.rs` does
- `crates/ssx3-gfx/src/enhance.rs`: a stage between a texture's decoding and its upload, empty unless a front end installs an `Enhancer`. Images are made on a thread of their own; the original shows until they are ready. A texture whose contents keep changing is left alone. A picture of a texture pack goes first.
- `ui_image.rs`: `undither` (acts only where close colours alternate A B A), `enlarge` (x4, or x2 past 256 texels, no halo), `sharpen` (lettering).
- `ui_font.rs`: a game font is one 16-level texture with a glyph table (`Font_ParseGlyphs` 0x391788, `cFont` in `ssx3-game-base/src/font.rs`). Each letter is redrawn in the same box, so the game's layout is untouched, at the weight with the same ink. A glyph the vector font does not draw alike (button pictures) keeps its own shape, sharpened.
- 2D means the draws of layer 9 and up (`Tag::hud`): menus and HUD.
- Settings: `ui_hd.smoothing` (`off`, `menus`, `everywhere`), `ui_hd.lettering` (`off`, `sharp`, `vector`). `off` is the original.
- Computed at run time from the player's own disc: no game picture is in the repository.

## List the interface's pictures
`SSX3_UI_DUMP=<dir>` writes each 2D picture once, with its name in the game, and `index.tsv` (file, format, dithering step or `-`). Game data: never commit or share it. Needs one of the New settings on.

## Plan: a redrawn interface
Every screen is made of a few widgets, each placing named pictures and text: `UIText`, `UIIcon` (0x398a78), `UIMenu` (0x39b6a0), `UIListBox` (0x399f00), `UIPair` (0x39c130), `cUIGroup` (0x398868), `cUIProgress` (0x39c300), `cUISlider` (0x39e130), over `Render2D_*` (0x38e118 to 0x3a3280).

So keep the game's logic, layout, animation and text, and replace the pictures by name with **original vector drawings** (SVG files drawn for this project, turned into pixels at the window's size) in the `Enhancer`. One drawing serves every screen that uses the picture. Not a trace of the game's logos or artwork. Rebuilding the screens in another toolkit would mean redoing the input, animation and online logic of about 130 classes for the same look.

| Step | What | Classes |
| --- | --- | --- |
| 0 | Dithering, outlines, fonts, everywhere | done, to check in game |
| 1 | Proof: main menu | `cFEStateMainMenu`, `cFEStateBackground` |
| 2 | Shared parts: panels, frames, cursors, buttons, sliders, scroll bars | widgets above |
| 3 | In-race HUD: position, course bar, trick meter, combo, stars | `cOVStateHUD1P` |
| 4 | Pause, map, results, standings | `OVScreen*` (48) |
| 5 | Rider: selection, equipment, attributes, Uber Tricks | `cFEStateChar*`, `CharEquip`, `UberTrick`, `BuyAttrib` |
| 6 | Lodge, rewards, options, profiles, loading | other `cFEState*` (73 in all), `cFELoad*` |

Left out: the online screens (`cFEStateNet*`, lobby, chat), which have no server any more, and the title logo.

## Credits
Orbitron, by The Orbitron Project Authors (https://github.com/theleagueof/orbitron), SIL Open Font License 1.1: `crates/ssx3/assets/fonts/Orbitron-OFL.txt`.
