# Ambiance : lumières, musique, panneaux, planches

Questions de Mode7 du 2026-12-29. Rien n'est codé : lu dans le code, à vérifier avec l'ISO.

| Demande | Possible ? | Appui dans le code |
|---|---|---|
| Couleurs des halos de spots et néons | Oui | Une couleur par halo (+0x10, `docs/investigation/world-lights.md` §6), dessiné par `LensFX_DrawFlareQuad` (0x2e2868) |
| Couleurs des tubes, enseignes, faisceaux | Oui, plus long | Probablement des textures ou couleurs figées dans le décor : teinte à ajouter dans le moteur de rendu, objet par objet |
| Lumière portée sur le rider | Oui | Lampes : couleur +0x20, intensité +0x14. Le terrain n'est pas éclairé par elles |
| Réaction à la musique | Oui | `MusicPlayer_GetMsToNextBeat` (0x2b4920), `SongInstance_GetBeatIndex` (0x2b2778) : le jeu connaît le battement |
| Panneaux publicitaires | Oui | `SSX3_TEX_DUMP=1`, puis `textures/replace/<nom>.png` (`docs/options.md`, « Texture packs ») |
| Éditeur de planches | Oui | Même remplacement d'image |

- Musiques ajoutées par Mode7 : pas de battement connu, il faudra analyser le tempo.
- Une image remplacée l'est partout où elle sert : un panneau répété change partout, et une planche
  personnalisée apparaît sur chaque rider qui porte ce modèle.
- Les images extraites sont des données du jeu : jamais dans le dépôt.
- Lumières : écrire la couleur au dessin, pas dans les données de la piste, pour pouvoir revenir à
  l'original. Éviter les flashs rapides plein écran (photosensibilité), prévoir un réglage d'intensité.
