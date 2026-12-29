# Contrôles : coup de poing et rails

Demandes de Mode7 du 2026-12-29. Codé dans `crates/ssx3-game/src/mods/controls.rs`, testé sans
le jeu (pas d'ISO) : **les sensations restent à valider en jeu**. Joueurs locaux seulement, les
riders de l'ordinateur gardent l'original. Réglages Legacy / New dans l'overlay F10, effet immédiat.

Règle de Mode7 : tout changement des commandes a son option Legacy / New.

## Coup de poing au décollage (`SSX3_AIR_PUNCH`, `0` = Legacy)

- Cause : en l'air, `RiderNaturalAirSub_HandleInput` (0x12f730) s'arrête tant que le bouton est
  tenu (`is_punch_held`). Ni rail, ni handplant, ni passage à l'état Spin (5), celui des tricks.
- Correctif : au premier pas en l'air, le coup est relâché ; son animation se joue. Les tricks
  s'ouvrent quand elle finit (couche 1 de l'animation, entrées 3 et 0xd).
- Astuce : `init_grab_held = 0x7f`, un trick qui n'existe pas, retient l'état Spin pendant le coup.
- Le saut par ollie passe par un autre état (Prewind) et n'est pas modifié.

## Accroche des rails au sol (`SSX3_RAIL_ASSIST`, `0` = Legacy)

- Cause : la planche accroche un rail à moins de 30 unités (`Rider_ProbeRail`, 0x1086b8), mais le
  corps le percute à moins de 50 (`Rider_HandleWallRailContact`, 0x106f78). Entre les deux, on
  trébuche.
- Correctif : au sol, si l'accroche échoue, second essai à 50 unités, avec la formule que le jeu
  utilise déjà une fois sur le rail (canal `slewed[9]`). La portée le long de la planche passe
  aussi de 100 à 170. En l'air, rien ne change.
- Pour doser : `GROUND_RAIL_BLEND` (0 = 30 unités, 1 = 50).

## Tests

`cargo test -p ssx3-game --lib mods::`. Les exécutions headless jouent l'original par défaut
(`mods::default_off`), pour que les replays restent identiques.
