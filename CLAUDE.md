# CLAUDE.md — SSX 3: Director's Cut & Free Solo Edition

## 1. Objectif du projet
Transformer le portage natif Rust [ssx3-decomp](https://github.com) (basé sur la version PS2 NTSC-U `SLUS-20772`) en une édition ultime modulaire : 1080p/4K, 60-240 FPS stables, textures HD, audio remastérisé 48 kHz, confort moderne (QoL), effets réactifs aux combos et mode exploration « Free Solo » en vue subjective.

## 2. Règles d'architecture obligatoires (STRICT)
1. **Isolation totale des modifications (`src/mods/`) :**
   - Ne jamais mélanger la logique des nouvelles fonctionnalités directement dans le code décompilé/recompilé d'origine.
   - Créer un module racine `src/mods/mod.rs` contenant des sous-modules strictement découpés :
     - `src/mods/config.rs` (état global sérialisé en JSON + menu debug overlay `egui` activable via `F2`).
     - `src/mods/progression.rs` (déblocage cosmétiques/Uber Tricks à 0 % + système de presets de skins cohérents par personnage).
     - `src/mods/qol.rs` (skip cut-scenes hélico/lodge, téléportation carte globale, langue DJ Atomika, Free Cam en pause).
     - `src/mods/combo_vfx.rs` (flammes dynamiques sur os `Bone_L_Hand`/`Bone_R_Hand` à x10, `Bone_Head` à x20, planche à x30).
     - `src/mods/visual_aids.rs` (rendu wireframe/tube des splines de rails, murs Out-of-Bounds à proximité, surbrillance flocons, HUD Monster Tricks + indicateur FS/BS).
     - `src/mods/free_solo.rs` (désactivation des néons/spots/feux d'artifice/marquages au sol tout en conservant les bâtiments, HUD minimal, caméra subjective sur `Bone_Head` avec lissage d'horizon).
     - `src/mods/controls.rs` (coup de poing au décollage, accroche des rails, en Legacy / New).
     - `src/mods/audio_engine.rs` (surcharge audio HD 48 kHz `.wav`/`.ogg` par profil `normal` / `free_solo` + lecteur de playlist custom MP3/OGG).
2. **Hooks minimaux :**
   - Dans les fichiers d'origine (`src/main.rs`, boucle de rendu `wgpu`, boucle physique, chargeur d'assets), n'insérer que des appels d'une seule ligne vers `crate::mods::hooks::*`.
3. **Validation systématique :**
   - Avant de considérer une tâche terminée, exécuter `cargo check` et `cargo clippy -- -D warnings` (ou `cargo build --release`).
   - Ne jamais casser la physique d'origine ni corrompre les sauvegardes standard.

## 3. Méthode d'exécution rapide (Sprint Bonus Tokens)
- **Étape A — Cartographie :** Avant d'écrire une fonctionnalité, inspecter le code existant pour trouver les structures déjà présentes (splines de rails, squelette/bones, state machine des cinématiques, chargeur de textures HD) et documenter les chemins exacts dans la section 4 ci-dessous.
- **Étape B — Développement par vertical slice :** Implémenter d'abord le squelette de `src/mods/` et l'overlay `F2` avec des interrupteurs fonctionnels, puis remplir chaque sous-module l'un après l'autre.
- **Étape C — Commits atomiques :** Proposer un message de commit clair après chaque sous-module fonctionnel.

## 4. Cartographie du dépôt (à mettre à jour par Claude au fil des découvertes)

Le dépôt est un workspace Cargo sans `src/` à la racine. **`src/mods/` désigne ici `crates/ssx3/src/mods/`** (le crate de la fenêtre), où `crate::mods::hooks::*` fonctionne tel quel. `0x…` est l'adresse de la fonction d'origine ; toutes les fonctions, avec leur nom, sont dans `generated/functions.tsv`.

**Point d'accroche des mods.** Le moteur sait déjà envelopper une fonction du jeu par son adresse (`crates/ssx3-plugin/src/hooks.rs`, `Hooks::chain`). Les mods passent par là : aucun fichier décompilé n'est modifié.

- **Point d'entrée & boucle principale :**
  - `crates/ssx3/src/main.rs` appelle `ssx3::run` dans `crates/ssx3/src/lib.rs` (`App`, `window_event`, `RedrawRequested`, `step`, `show`).
  - Moteur : `crates/ssx3-engine/src/lib.rs` (`Engine::boot`, `step`, `pace`, `pause`) et `boot.rs`. Tâches du jeu : `crates/ssx3-game/src/game/bx/{mainjob,loopjobs}.rs`. Cadence 60/120/144/240 Hz : `crates/ssx3-game/src/tick.rs` (`SSX3_TICK_HZ`).
  - Touches déjà prises : F10 (réglages), F11 (plein écran), F12 (capture). F2 est aux mods.
  - Physique et riders : `crates/ssx3-game-ai` ; `AI_Update` 0x128af0 (`ai_12.rs`).
- **Rendu `wgpu` & chargeur de textures HD :**
  - `crates/ssx3-gfx/src/{lib,draw,post,tex,pack,options}.rs`, shaders `*.wgsl` à côté ; dessins natifs dans `crates/ssx3-game/src/packetless/` ; présentation dans `crates/ssx3/src/present.rs`.
  - Textures HD : `crates/ssx3-gfx/src/pack.rs` charge `textures/replace/<hash>.png` ; `SSX3_TEX_DUMP=1` extrait les originales ; `tools/upscale-textures.py`.
  - Résolution et champ de vision : `SSX3_RENDER_SIZE`, `SSX3_RENDER_SCALE`, `SSX3_FOV`.
- **Squelette rider (`bones`) & système de particules :**
  - Les noms `Bone_L_Hand`, `Bone_R_Hand` et `Bone_Head` n'existent pas. Les vrais os, dont l'indice est gardé dans le rider : `handleft` (`Rider+0x8b0`), `handright` (`+0x8b8`), `head` (`+0x8a8`), `board_childg` (`+0x8a4`). Voir `docs/investigation/structs/rider.md`.
  - `RiderModel_FindBone` 0x310c48 (`crates/ssx3-game-animation/src/animmodel.rs`), `Rider_UpdateSkeleton` 0x11eb98 (`crates/ssx3-game-ai/src/rider_7.rs`).
  - Effets attachés aux os : `crates/ssx3-game-visualfx/src/attachedemitterfx.rs`, `cBoltOnFXInterface_CreateEmitter` 0x2ecc28 (`lensfx.rs`).
  - Combo : `RiderMetrix_AddComboPoints` 0x117638, `_ResetCombo` 0x1175f8, `_OnWipeout` 0x119b08 (`crates/ssx3-game-ai/src/ridermetrix_{4,5}.rs`).
- **Géométrie des pistes, splines de rails & triggers OOB :**
  - Chargement : `GameModule_LoadWorld` 0x22f6b0 (`crates/ssx3-game-main/src/gameload_5.rs`) ; streaming : `crates/ssx3-game-world`.
  - Rails : `OverlapList_FindNearestRail` 0x334680 (`crates/ssx3-game-intersect/src/worldsphtree_8.rs`), `SplineModifier_EvalPathAtDistance` 0x345248 (`object_call_helpers.rs`).
  - Hors-piste : aucun volume OOB trouvé. Les remises en piste passent par `Rider_ForceReset` 0x1235f8, `Rider_CheckResetPath` 0x116120 et les scripts du monde.
  - Flocons : `WScriptMan_CollectItem` 0x30b9a0 (`crates/ssx3-game-wscript/src/wscriptman.rs`).
- **Système audio & voix DJ :**
  - `crates/ssx3-snd`, `crates/ssx3-audio` (sortie 48 kHz), `crates/ssx3-game-sound`.
  - DJ : `SSXAudioSystem_IsDJSpeechOn` 0x29f0d8 (`soundsys_2.rs`), `SpeechInstance_PlayEvent` 0x2b04d8 (`bankmonitor_4.rs`), langue : `Speech_GetLanguageFromSuffix` 0x2b03b8 (`bankmonitor_5.rs`).
  - Musique : `SSXAudioSystem_LoadPlaylist` 0x289520 (`audio_config.rs`), `MusicPlayer_PlaySong` 0x2b35a0 (`bankmonitor_9.rs`).
- **Structure de sauvegarde & inventaire rider :**
  - Carte mémoire native : `crates/ssx3-mc/src/lib.rs`, fichier `saves/ssx3-mc0.ps2` ; contenu : `crates/ssx3-game-be/src/beintsavefile.rs`.
  - Tenues et planches (« Bolts ») : `BEBoltInt_GetBoltState` 0x14ada8 (`belibrary_4.rs`) ; Uber Tricks : `BEBAGTInt_TestUberTrickBitA` 0x14ffb8 (`beintbagt.rs`). `crates/ssx3-game/src/career_guard.rs` montre comment changer un résultat sans qu'il entre dans la sauvegarde.
  - Réglages des mods : `saves/ssx3-mods.json`, à part.
- **Caméra, HUD & cinématiques :**
  - `GameCamera_ComputeView` 0x15e668 (`crates/ssx3-game-camera/src/camera.rs`), `cOVStateHUD1P_Render` 0x1ec3f8 (`crates/ssx3-game-fe/src/hud_render.rs`).
  - `ScriptEngine_QueueRaceCutscene` 0x27ac60 (`crates/ssx3-game-scripter/src/ssxscriptengine_8.rs`), lodge : `OVScreenEnterLodge_Init` 0x1f7198 (`crates/ssx3-game-fe/src/ovstateenterlodge.rs`).

## 5. Amélioration des arrière-plans & panoramas (`src/mods/graphics_env.rs`)
Ajouter un sous-module `src/mods/graphics_env.rs` (relié à `config.rs` et au menu overlay `F2` / `L3+R3`) avec les contrôles en temps réel suivants :
- **Brouillard atmosphérique (`fog_start`, `fog_end`, `fog_density`) :** Intercepter les uniformes de brouillard envoyés aux shaders `wgpu` et exposer deux curseurs multiplicateurs (`0.1x` à `10.0x`) pour dégager la vue sur la vallée et les sommets environnants depuis le Peak 3.
- **Distance de niveau de détail (`lod_distance_multiplier`) :** Multiplier les seuils de bascule LOD des secteurs de piste, arbres, rochers et bâtiments (`1.0x` à `10.0x`, avec option *Force LOD 0* pour la PS5 sous Linux).
- **Plan de coupe lointain (`z_far_multiplier`) :** Étendre la distance `z_far` de la matrice de projection de la caméra proportionnellement au recul du brouillard afin d'éviter tout découpage (*clipping*) des montagnes lointaines et de la skybox.
- **Profils rapides dans l'overlay :** Prévoir un bouton **« Preset PS2 Origine »** (`1.0x`) et un bouton **« Preset PS5 Panorama HD »** (`fog_start x4`, `LOD x6`, `z_far x4`) pour basculer instantanément entre les tests légers sur PC et le rendu maximal sur PS5.

### Ce que le jeu permet réellement (relevé du 29 décembre)
- **Brouillard :** ce n'est pas un uniforme de shader mais une passe sur l'image finie (`crates/ssx3-game/src/packetless/fog.rs`). Le module multiplie les valeurs que le jeu lui donne à chaque image (`WorldPainter_GetFog08/10/18` : densité, début, fin).
- **LOD du terrain :** trois niveaux de tessellation selon la distance. Les listes du jeu sont petites (50 carreaux fins, 220 moyens, 75 mixtes) et laissent tomber ce qui dépasse, ce qui ferait des trous. Le module replie ces carreaux sur un niveau plus grossier et abaisse le multiplicateur réel jusqu'à ce que tout tienne : x6 et *Force LOD 0* sont donc des maximums demandés, pas garantis. Les dépasser demanderait d'agrandir ces listes dans le code d'origine (`crates/ssx3-game-render/src/bezierman.rs`).
- **Riders :** trois modèles selon la taille apparente, multipliés aussi.
- **Arbres, rochers, bâtiments :** aucun LOD de distance dans le jeu (`docs/investigation/world-instances.md`) ; seul le plan lointain les coupe.
- **`z_far` :** celui de la caméra (`GameCamera_ComputeView`). Le chargement des secteurs garde la distance d'origine, sa mémoire étant prévue pour elle : on ne voit pas au-delà des secteurs chargés.
- **Preset PS5 :** `fog_end` passe aussi à x4, sinon le brouillard cacherait tout ce que `z_far` dégage.

## 6. Notes par sujet (`docs/mods/`)
Lire la note du sujet avant de commencer, y écrire toute découverte utile avant de finir.
- `docs/mods/architecture.md` : organisation des mods, ajout d'un hook, compilation et tests.
- `docs/mods/rendu-brouillard-lod.md` : brouillard, LOD, `z_far`, textures HD.
- `docs/mods/rider-combo-effets.md` : os, combo, particules, FS/BS.
- `docs/mods/monde-rails-hors-piste.md` : rails, remises en piste, flocons, décor.
- `docs/mods/audio-dj.md` : voix, musique, langue.
- `docs/mods/sauvegarde-progression.md` : carte mémoire, tenues, Uber Tricks.
- `docs/mods/camera-hud-cinematiques.md` : caméra, HUD, cinématiques, carte globale.
- `docs/mods/smoothness.md` : fluidité, chargements, cinématiques, sauvegarde en pause (`saves.rs`).
- `docs/mods/free-cam.md` : mode photo en pause (`free_cam.rs`), caméra libre en Free Solo (proposition).
- `docs/mods/controls.md` : coup de poing au décollage, accroche des rails.
- `docs/mods/rumble.md` : vibrations de la manette.
- `docs/mods/select-recovery.md` : règle du Select.
- `docs/mods/visual-aids.md` : sauts au-dessus du vide, minimap, flocons.
- `docs/mods/challenge-display.md` : consignes des défis, flèche de slalom.
- `docs/mods/atmosphere.md` : lumières, musique, panneaux, planches.
- `docs/mods/winter-games.md` : mode Winter Games.

Tout changement des commandes du jeu a son option Legacy / New.
