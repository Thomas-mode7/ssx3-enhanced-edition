# ROADMAP — SSX 3: Director's Cut & Free Solo Edition

## 1. Prérequis matériels, logiciels et légaux
- **Jeu original requis :** Image disque personnelle de **SSX 3 (PS2 NTSC-U — `SLUS-20772`)** (obligatoire pour l'exécutable recompilé) + optionnellement **SSX 3 (PS2 PAL — `SLES-51697`)** pour extraire les pistes vocales françaises de DJ Atomika.
- **Chaîne de compilation Rust :** [Rustup (stable)](https://rustup.rs) (`rustc`, `cargo`) + outils C/C++ natifs de votre OS (Visual Studio Build Tools sur Windows, `build-essential` sur Linux, Xcode Command Line Tools sur macOS).
- **Dépôt de base :** [andersfischernielsen/ssx3-decomp](https://github.com/andersfischernielsen/ssx3-decomp).
- **Outils communautaires d'extraction & modding :**
  - [GlitcherOG/SSX-Collection-Multitool](https://github.com/GlitcherOG/SSX-Collection-Multitool) (extraction/édition des archives `.wld`, `.pbd`, textures `.ssh` et sons).
  - Packs de textures HD communautaires (format compatible avec le chargeur HD de `ssx3-decomp`).
- **Outils IA locaux recommandés pour l'audio HD (Phase 4) :**
  - [AudioSR](https://github.com) (upscale des bruitages 22 kHz vers 48 kHz).
  - [DeepFilterNet](https://github.com) (nettoyage du souffle ADPCM des voix).

---

## 2. Plan de sprint intensif (29 décembre — 3 janvier)
Objectif : utiliser le bonus de tokens pour **cartographier 100 % du code, poser toute l'architecture modulaire et rendre jouables les fonctionnalités majeures** avant le 3 janvier.

### Jour 1 (29 déc.) — Initialisation, Cartographie & Fondation Modulaire
- [ ] Cloner `ssx3-decomp`, compiler la version de base en `--release` et valider 1080p/60+ FPS stables + chargement d'un pack de textures HD.
- [x] Lancer Claude avec `CLAUDE.md` pour scanner tout le dépôt et remplir la **Section 4 (Cartographie)**.
- [x] Créer l'arborescence complète `src/mods/` et intégrer le menu overlay `F2` (`egui`) permettant d'activer/désactiver chaque mod à chaud.

### Jour 2 (30 déc.) — Progression, Presets de Skins & Confort (QoL)
- [ ] **`progression.rs` :** Débloquer toutes les planches, tenues, accessoires et Uber Tricks dès le démarrage d'une carrière à 0 % (attributs de base intacts).
- [ ] **`progression.rs` :** Ajouter la sauvegarde/chargement de *Presets* esthétiques cohérents par personnage (`custom_riders.json`).
- [ ] **`qol.rs` :** Court-circuiter les cut-scenes de l'hélicoptère et de l'entrée au lodge.
- [ ] **`qol.rs` :** Activer la téléportation instantanée vers n'importe quel point depuis la carte globale et ajouter le mode **Free Cam** en pause.

### Jour 3 (31 déc.) — Effets Réactifs (Combo VFX) & Aides Visuelles / HUD
- [ ] **`combo_vfx.rs` :** Détacher les flammes permanentes des skins et les asservir au multiplicateur de combo (`x10` mains, `x20` tête, `x30` planche, extinction sur chute/fin de combo).
- [ ] **`visual_aids.rs` :** Ajouter le rendu optionnel en surbrillance des splines de rails/grind et les murs visuels d'alerte à l'approche des zones *Out of Bounds*.
- [ ] **`visual_aids.rs` :** Augmenter la visibilité/distance d'affichage des flocons (*Snowflakes*).
- [ ] **`visual_aids.rs` :** Ajouter le widget HUD configurable affichant les combinaisons des *Monster Tricks* choisis + l'indicateur **Frontside / Backside** en temps réel.

### Jour 4 (1er janv.) — Mode « Free Solo » & Vue Subjective
- [ ] **`free_solo.rs` :** Créer le basculeur *Free Solo* masquant les néons, spots, arches de course, feux d'artifice et marquages au sol tout en conservant tous les bâtiments.
- [ ] **`free_solo.rs` :** Activer le HUD minimal et couper automatiquement les voix du DJ et les bruitages d'arcade dans ce mode.
- [ ] **`free_solo.rs` :** Implémenter la **vue subjective** (caméra attachée à `Bone_Head` avec lissage des rotations et option de verrouillage d'horizon).

### Jour 5 (2 janv.) — Moteur Audio HD, Bande-son Custom & Langue DJ
- [ ] **`audio_engine.rs` :** Créer le système de surcharge audio HD 48 kHz (`assets/audio_hd/normal/` vs `assets/audio_hd/free_solo/`).
- [ ] **`audio_engine.rs` :** Intégrer le lecteur de playlist personnalisée (`assets/custom_music/` et `assets/free_solo_music/`) en MP3/OGG/FLAC.
- [ ] **`qol.rs` :** Ajouter le sélecteur de langue pour les voix de DJ Atomika (support des banques vocales FR extraites de l'édition PAL).

### Jour 6 (3 janv.) — Stabilisation & Documentation
- [ ] **Nettoyage & Documentation :** Vérifier la stabilité à 60+ FPS sur tous les sommets, corriger les avertissements `clippy`, documenter chaque module et figer une branche `v1-foundation` propre.
