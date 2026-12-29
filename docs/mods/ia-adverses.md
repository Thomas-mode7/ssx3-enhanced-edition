# IA adverses : profils, rubber banding, épreuves à plusieurs

Lecture du code (base PS2). Rien n'est essayé en jeu ni codé.

## Aujourd'hui

- Caractère selon la **place au départ** (1 à 5), pas selon le personnage : `ApplyDifficulty` 0x10c4f8
  (`ssx3-game-ai/src/computer_2.rs`). Agressivité 0 à 100 (boost au-dessus de 50), figures 0 à 1.
- Les sept attributs d'un CPU ont tous le même niveau : 1, 4 ou 7 selon le peak, `SetAttribsForPeak` 0x10c9a8
  (`computer_10.rs`).
- Équipement : `Rider_GetEquippedBolts` 0x11bbe8 lit le profil du rider. Un CPU utilise le profil 2,
  donc sans doute la tenue par défaut (à confirmer).

## Profils : un peloton de 50

Demande de Mode7 (2026-12-29) : 40 à 50 riders façon F-Zero, distingués par prénom, équipement et attributs ; un
Mac tout en noir avec cagoule, équivalent de la voiture noire de Ridge Racer ; des « gêneurs ».

Données : `profils-riders.json`, 10 originaux et 40 variantes (4 par personnage). Prénoms, styles et tenues sont
des choix de départ, pas des données du jeu.

- `base` : personnage qui prête son corps, ses animations et sa voix. `theme` : tenue visée, en mots.
  `equipement` : vide tant que les identifiants ne sont pas lus sur le disque.
- `attributs` : écart au niveau du peak, appliqué à 1/3, 2/3 puis 3/3 (peaks 1, 2, 3), arrondi. Somme nulle à chaque
  peak, sauf `boss`. Borner au maximum du personnage (0x5308e0).
- `agressivite`, `figures` : écarts aux valeurs de la place au départ, à recentrer sur les 5 riders tirés pour ne pas
  changer la difficulté moyenne. `riposte` : chance de rendre un coup (0,25 à l'origine, 0x10da10).
- `raccourcis` : `should_take_shortcuts`. `gene` : 0 à 1, envie de barrer la route.

### Ce que le code permet

| Besoin | Accroche |
|---|---|
| Deux Mac différents dans la même course | Les attributs sont rangés par personnage, donc partagés. Répondre par rider dans `BECharInt_GetAttrib0..6` (0x148410 à 0x1488f0) et `..Factor` (0x148d80 à 0x149690), qui reçoivent l'indice du rider |
| Tenue par rider | `Rider_GetEquippedBolts` 0x11bbe8 reçoit le rider : rendre la liste du profil |
| Prénom affiché | `BE_GetRiderDisplayName` 0x14ee58, par rider. Voir aussi 0x14ee28 et 0x14ef00 |
| Compétences | après 0x10c758 dans `ai_create_computer_riders` 0x129e20 (`ai_15.rs`). Repartir des valeurs d'origine : 0x10c758 est appelée plusieurs fois |

Les apparences (planche, vêtements) sont chargées par rider, mais la mémoire de 5 tenues différentes reste à mesurer.
Les commentaires et répliques garderont le nom du personnage de base.

### Gêneurs

À l'origine, un CPU ne barre pas la route : `CruiseChaseRider` 0x100f88 suit un autre CPU, `CruiseChaseRival`
0x100b90 vise un point 3 m devant son rival. Le gêneur est donc une conduite nouvelle : viser un point devant le
joueur, sur sa trajectoire, s'il est derrière et proche. Garde-fous proposés : un seul gêneur par course, action
de quelques secondes puis pause, rien dans les derniers mètres, réglage Jamais / Parfois / Souvent.

### Ombre, le Mac noir

Plus fort partout (+3 au peak 3), sans rubber banding. Apparition rare proposée, puis tenue offerte s'il est battu.
Le noir intégral demande une teinte ou des textures à part pour ce seul rider ; les textures de remplacement
(`textures/replace`) toucheraient tous les Mac.

## Rubber banding

`compute_rubber_band` 0x10def0 (`computer_7.rs`) change l'échelle de temps du rider CPU.

- Place 1 : aucun effet. Places 2 à 5 : ralenties au-delà de 500 m d'avance sur le joueur (0,91 à 500 m, environ
  0,45 à 1 km). Accélération : seulement avec le cheat « max AI ».
- Rien à moins de 500 m de l'arrivée, ni en multijoueur.
- Les seuils par place sont écrasés par ±500 m dans `ai_update_rider_relations` 0x10f560 : bug d'origine probable.
- Difficulté cachée 0 à 2 : monte ou baisse après deux victoires ou deux défaites (0x147d20, 0x147e18).

Réglage proposé, à trois positions :

| Position | Effet |
|---|---|
| Origine | inchangé |
| Désactivé | 0x10def0 rend toujours 1,0 |
| Équitable | comme Désactivé, plus de petits écarts bornés sur les risques et les erreurs, nuls en fin de course |

Option séparée : figer la difficulté cachée. Idée des écarts bornés : E. Jimenez, « The Pure Advantage ».

## Épreuves et free ride à plusieurs

- Types : 0 course, 1 slopestyle, 2 big air, 3 half-pipe. `number_ai - sim_ai` = rivaux réellement en piste.
- Épreuve simple : un vrai rival en slopestyle, aucun en big air et half-pipe ; les autres scores sont tirés de
  seuils (`GMHandler0_InitStandings` 0x239aa0).
- Slopestyle à 6 : `sim_ai` à 0, scores réels au classement. Half-pipe : plutôt 2 ou 3 CPU, départs décalés,
  sans collisions.
- Deux humains : freestyle déjà prévu (`cGMMPSlopeHandler`, slot 9).
- Free ride (`GMHandler2_Reset` 0x23b170) : `number_ai` = 0, pas d'entrée à deux joueurs. CPU : conduite de balade à
  écrire. Humain : écran partagé présent, chargement de la montagne à étudier.

Avec l'ISO : tracés IA sur ces pistes et hors épreuve, mémoire, écrans de résultats.
