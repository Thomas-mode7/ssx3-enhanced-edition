# Mods architecture

- Code: `crates/ssx3/src/mods/`. The repository has no `src/` at its root.
- `mod.rs`: the `MODULES` list; each module declares `MODULE` (title, status, game functions it targets, `install`, `ui`).
- `hooks.rs`: the only way in from `crates/ssx3/src/lib.rs`, one call per place.
- `config.rs`: the state, in `saves/ssx3-mods.json` (or `SSX3_MODS_CONFIG`). Values are clamped when read; an unreadable file is kept as `.json.invalid`.
- `overlay.rs`: the egui interface. `raster.rs`: draws it on the CPU.

## Choices made
- **egui without `egui-wgpu`**: the published version (0.38.1) needs `wgpu` 30, the repository uses 31. The overlay image goes through `Presenter::set_overlay`, which already existed.
- **Hooks by address**: the mods are an internal plugin (`directors-cut`), installed last, which wraps game functions with `Hooks::chain`. `SSX3_PLUGINS=0` turns them all off.
- A neutral setting changes nothing: the original code runs alone.
- The overlay pauses the game; an active change runs 3 frames so that it shows behind.

## Adding a feature to a module
1. Find the game function in `generated/functions.tsv` or `crates/ssx3-game/overrides.txt` and add it to `points`. A test checks the address, the name and that a hook slot exists.
2. Write the hook (`static PREV: Prev`, then `PREV.call(c)`), install it in `install`, set `status` to `Status::Active`.
3. A hook only sees calls that go through the slot (`gcall`, `call_full`, `gvcall`). A direct Rust call bypasses it: check the caller.
4. A typed object (`GameCamera`, `Rider`...) is read and written with `c.object::<T>(address)`, not as raw memory.

## Building and testing
- `cargo` is in `~/.cargo/bin`; `rust-toolchain.toml` pins Rust 1.101.0.
- `cargo clippy -p ssx3`, then `cargo test -p ssx3 --lib mods::`.
- Overlay images: `SSX3_MODS_SNAPSHOT=<folder>` with the tests.
- Without the disc image, everything but the game itself can be checked. With it: `cargo setup`, then `cargo build --release`.
- A full release build is long on a mini PC with 13 GB of memory (28 to 41 minutes) and takes almost all of it: run nothing else meanwhile.
- `orig/`, `generated/ee/` and the disc image are never shared.
