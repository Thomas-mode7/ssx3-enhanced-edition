# Free Solo soundtrack (from the code, not yet heard in game)

The player's own songs in place of the game's music, in Free Solo only. Code: `crates/ssx3/src/mods/free_solo_music.rs` (hooks, folder, mixing) and `stems.rs` (songs, player). Page "BO Free Solo" of the F2 overlay, on by default; it needs Free Solo itself to be on.

**When.** `free_solo.enabled`, and a free ride: byte `0x535c10` = 4 and byte `0x535c11` = 0, the same test as `free_solo::playing`. With no readable song, the game's music plays as usual.

## The folder

`assets/free_solo_music/` next to the game's data, or `SSX3_FREE_SOLO_MUSIC`. Git ignores it: no song goes in the repository. It holds, in name order:

- **a sound file** (`.mp3`, `.ogg`, `.flac`, `.wav`): one full song, played once, then the next. It does not react to the ride;
- **a folder with a `song.json`**: tracks played together, which come and go with the ride.

One or two channels, 15 minutes at most. Any rate is converted to 48 kHz. For tracks that loop, prefer WAV or FLAC at 48 kHz: an MP3 may gain silence at its ends. All the tracks of a song must have exactly the same length.

```json
{
  "title": "Example",
  "bpm": 90,
  "loops": 2,
  "loop_start": 0,
  "layers": [
    { "file": "pads.flac" },
    { "file": "bass.flac", "from": 0.25 },
    { "file": "drums.flac", "from": 0.5, "air": "drop" },
    { "file": "air.flac", "air": "only" }
  ]
}
```

- `loops` (2): rounds before the next song; the last bar fades out. `loop_start` (0): seconds where later rounds start, after an intro. `beats_per_bar` (4).
- `from` (0): the energy, 0 to 1, at which the track enters. It follows the speed, full at 90 km/h, over 8 s up and 10 s down.
- `air`: `keep` (default), `drop` (out during jumps), `only` (jumps only). `gain` (1).

Tracks enter and leave on a bar, over a bar; jumps act on the next beat, over two beats.

## How

- Each frame, after `SSXAudioSystem_Update` 0x285bf8, the game's music gain (`sound_volume[1].applied_volume`) is set to zero. On leaving, `SSXAudioSystem_SetChannelVolume` 0x287700 puts it back; the player's setting is never changed.
- Speed and jumps come from the hook on `SSXAudioSystem_UpdateMusicIntensity` 0x28c8c8, shared with the wind.
- The sound is added at 48 kHz by `ssx3_audio::add_mixer`. Its volume is the overlay's times the game's music volume.
- Each mixed block, `ssx3_audio::beat::set` gets the song's position in beats, for effects that follow the music. A lone file has no known tempo and gives none.
- The next song is read on a thread of its own, wholly in memory (about 11 MB a minute and a track).

`SSX3_SONG=<file or folder> cargo test -p ssx3 --lib a_given_song_is_read -- --nocapture` checks that a song can be read.

**To check in game**: the level against the board and the wind, the silence of the game's music, its return after the ride, pause, and the speed thresholds.

## Credits

Decoding: [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0).
