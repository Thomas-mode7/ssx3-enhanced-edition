# Mode « Winter Games »

Demandé par Mode7 le 2026-12-29. Étudié dans le code, rien n'est codé ni vu en jeu.
Depuis l'écran titre : une épreuve ou une playlist, réglages au choix, podium après chaque épreuve,
jeu à plusieurs au tour par tour.

## Ce qui existe déjà

- **Départ direct** : `event_boot.rs` (`SSX3_EVENT`, `SSX3_RIDER`) règle l'épreuve et le rider, saute les
  menus et passe les écrans jusqu'au compte à rebours. À rendre appelable en cours de partie, pas
  seulement au lancement : la playlist rappelle `start` après chaque épreuve.
- **Épreuves** : 5 courses, 3 slopestyles, 3 big airs, 3 superpipes ; plus le backcountry.
- **Podium** : `ScriptEngine_QueueRaceCutscene` (0x27ac60) lance la scène avec les 3 premiers. Le jeu la
  réserve au mode carrière, à la dernière manche, à une seule vue et à un humain dans les 3 premiers.
- **Menu titre** : `cFEStateMainMenu_OnWidgetAction` (0x194ea8). L'entrée du menu est à ajouter.

## Réglages

| Réglage | Où | Effort |
|---|---|---|
| Attributs | `BECharInt_SetAttrib0..6` (0x1483a0...) : table active, la sauvegarde n'est pas touchée | petit |
| Jauge au départ, jauge toujours pleine | `boost_power_bar` du rider (0 à 1), `Rider_AddBoost` (0x10e098) | petit |
| Ubers équipés | `BEBAGTInt_SetUberTrickButton` (0x14fd80) | petit |
| Monster Tricks | table de 24 (0x116e08) ; conditions de déclenchement à lire | moyen |
| Chrono | `AI_UpdateRaceTimeLimit` (0x12bb20) pour les courses ; autres épreuves à lire | moyen |
| Hyper rotation | `spin_rate`, `flip_rate` du rider ; risque d'atterrissages impossibles | moyen |
| Turbo permanent | `boost_mode`, `boost_max_speed` ; risque de traverser le décor | moyen |
| Figures interdites | figure annoncée au script par `PostTrickEvent` (0x309918) ; mieux : 0 point plutôt que bloquer la touche | moyen |

## Règles à tenir

- Riders et réglages propres au mode : ni l'argent, ni les records, ni la carrière ne changent. Couper
  l'enregistrement des résultats (`BEScoreInt_SubmitRaceResult` 0x154ab8, `RecordEventResult` 0x1559a8).
- Les réglages abusés sont affichés sur le podium et ont leur propre classement.
- Podium gardé ici, même si les autres cinématiques sont supprimées. Croix le passe.
- Commandes : options Legacy / New inchangées.

## Tour par tour

2 à 8 joueurs, une ou plusieurs manettes. Chaque joueur passe seul sur la même épreuve : écran « À toi »,
Croix, compte à rebours. Classement au temps ou au score, médailles et points cumulés sur la playlist.
Le podium du jeu prend ses acteurs parmi les riders présents dans l'épreuve : avec des passages en solo,
les autres joueurs n'y sont pas. À tester ; sinon, écran de podium à nous.

## Adversaires en freestyle

Détail : `ia-adverses.md` (branche `claude/project-thread-7ekyuq`). En épreuve simple, la plupart des
rivaux sont simulés : 1 seul vrai sur la piste en slopestyle, aucun en big air et half-pipe. Leurs
scores sont tirés au sort. Le podium du jeu risque donc d'y manquer d'acteurs, même avec un seul joueur.
Le freestyle à deux humains existe déjà (`cGMMPSlopeHandler`).

## Réglages des adversaires

Demandé par Mode7 (2026-12-29) : les réglages des adversaires sont débrayables ici, jusqu'à un peloton
composé uniquement de gêneurs. Écran Winter Games (valeurs proposées, pas encore validées) :
- peloton : mélangé, un seul rôle, persos cachés, cinq fois le même rider, cinq riders choisis ;
- gêneurs : Jamais, Parfois, Souvent, En permanence ;
- niveau des CPU, et rubber banding : Origine, Désactivé, Équitable.

La limite d'un gêneur par course
ne vaut que hors de ce mode. Profils et comportements : `profils-riders.json` et `ia-adverses.md` (PR 3) ;
ce mode ne fait que les exposer.

## Étapes

1. Une épreuve lancée depuis un menu, avec attributs et jauge.
2. Playlist, points et tableau des médailles.
3. Podium après chaque épreuve.
4. Tour par tour.
5. Réglages abusés, figures interdites, chrono.
6. Réglages des adversaires, quand ceux de la PR 3 sont codés.

Le code ira dans `crates/ssx3/src/mods/` (branche `directors-cut`), une fois sur GitHub.
