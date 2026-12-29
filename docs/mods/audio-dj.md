# Audio and DJ (from the code)

- Mixing is already at 48 kHz: `crates/ssx3-snd`, `crates/ssx3-audio`; game logic: `crates/ssx3-game-sound`.
- Voice switches: DJ `SSXAudioSystem_IsDJSpeechOn` 0x29f0d8, announcer `IsPASpeechOn` 0x29f128, arcade `IsArcadeSpeechOn` 0x29f160.
- Voices: `SpeechInstance_PlayEvent` 0x2b04d8, `SSXAudioSystem_PlayDJChatter` 0x2a2e50. Language: `Speech_GetLanguageFromSuffix` 0x2b03b8.
- Music: `SSXAudioSystem_LoadPlaylist` 0x289520, `MusicPlayer_PlaySong` 0x2b35a0, `SelectNextSong` 0x2b42b8, `CreateStream` 0x2b1780.
- Replacing a file of the disc: `add_overlay` and `add_read_patch` in `crates/ssx3-game/src/native_files.rs`, or `SSX3_DATA_OVERLAY_DIR`.
