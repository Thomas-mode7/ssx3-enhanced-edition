# Multijoueur en réseau façon sandbox

Étude, lecture du code (base PS2). Rien de codé ni d'essayé.

Demande de Mode7 (2026-12-29) : en réseau plutôt qu'en écran partagé ; plusieurs persos se retrouvent sur une
épreuve ou un sommet.

## Ce que le jeu PS2 avait

- Jeu en ligne à **deux** : les manettes sont échangées et les deux consoles rejouent la même partie
  (`InputSync_Update` 0x2373b8, `cGameComm`, contrôle périodique dans `AI_UpdateRaceTimeLimit`).
- Salons et amis (`cFEStateLobbyMenu_*`, crate `ssx3-game-dirtysock`), liés aux serveurs d'EA.
- Le code distingue un rider distant : `Rider.is_local` (+0x87c) à 0. Sons et HUD en tiennent compte.
- Le portage n'a **pas** de réseau : le transport (`ssx3-game-sys/src/dirtyrpc.rs`) est inactif et le menu Online
  s'arrête à la configuration (`docs/plans/configurable-tick-rate.md`).

## Choix proposé : des « marionnettes »

Chaque joueur fait tourner son propre jeu et envoie l'état de son rider. Les autres le voient en interpolation.

| | Échange des manettes (PS2) | Marionnettes |
|---|---|---|
| Joueurs | 2 | jusqu'à 6 (six places de riders) |
| Montagne | même zone pour tous | chacun charge la sienne, sans laisse |
| Fréquence d'image | identique chez tous | libre |
| Pause, téléportation, départ en cours | bloque l'autre | libre |
| Bousculades | exactes | approximatives, à ajouter ensuite |

Le replay sait déjà écrire et relire l'état d'un rider (`RiderBase_LoadState` 0x111d98, `RiderAnim_SaveState`
0x104d68, `RiderModel_SaveState` 0x310ea8) : base probable du paquet. Une marionnette occuperait une place de CPU.

## Étapes

1. Deux jeux sur le même PC : voir l'autre rider en free ride, sans collision.
2. Réseau local, puis Internet par adresse directe. Nom et tenue de chacun.
3. Se rejoindre sur un sommet, lancer une épreuve ensemble, scores et temps partagés, podium.
4. Bousculades, puis serveur relais si l'adresse directe gêne.

## À vérifier avec l'ISO

- Créer un rider en free ride (le jeu y met 0 CPU) ; mémoire pour plusieurs modèles.
- Rider distant dans une zone non chargée chez soi : le cacher.
- Taille d'un état de replay, et si sa relecture suffit à animer un rider hors replay.

Ne jamais envoyer de données du jeu : chaque joueur a son ISO. Lié : `ia-adverses.md`, mode Winter Games.
