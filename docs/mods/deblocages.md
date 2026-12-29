# Déblocages : riders cachés, tenues, codes

Sources, reformulées : vix v1.6 et gondee v1.0 (PS2), E. Robertson v0.1 (GameCube). Non vérifié en jeu.

## Riders cachés (20)

Ce sont des apparences : attributs et Ubers du rider choisi, sans voix ni accessoires.

| Rider | Condition | Code |
|---|---|---|
| Brodi | 20 000 $, peak 1 | zenmaster |
| JP | 20 000 $, peak 1 | - |
| Marisol | 20 000 $, peak 1 | - |
| Eddie | 40 000 $, peak 2 | worm |
| Luther | 40 000 $, peak 2 (20 000 $ selon gondee) | bronco |
| Marty | 40 000 $, peak 2 | back2future |
| Seeiah | 40 000 $, peak 2 | - |
| Hiro | toutes les cartes à collectionner | slicksuit |
| Svelte Luther | tous les jouets | notsosvelte |
| Stretch | tous les posters | windmilldunk |
| Bunny San | tous les dessins | wheresyourtail |
| Jurgen | tous les objectifs du peak 1 | brokenleg |
| Snowballs | tous les objectifs du peak 2 | betyouveneverseen |
| NW Legend | tous les objectifs du peak 3 | callhimgeorge |
| Cudmore | objectif gains du peak 3 | milkemdaisy |
| Churchill | objectif freestyle du peak 3 | tankengine |
| Unknown Rider | objectif course du peak 3 | finallymadeitin |
| Canhuck | objectif exploration du peak 3 | greatwhitenorth |
| Gutless | une médaille à chaque épreuve | boneyardreject |
| Far East Myth | 100 % partout | - |

## Codes de récompenses (Options, Cheats)

| Contenu | Code |
|---|---|
| Toutes les planches | graphicdelight |
| Tous les peaks | biggerthank7 |
| Accessoires du lodge, peak 1 | shoppingspree |
| Musiques de la playlist | djsuperstar |
| Dessins / posters / jouets / cartes / vidéos | naturalconcept / postnobills / nogluerequired / gotitgotitneedit / myeyesaredim |

Piste pour `progression.rs` : le jeu a déjà ces déblocages globaux. Retrouver les fonctions appelées par
`graphicdelight` et `shoppingspree` évite d'écrire la progression à la main. Aucun code connu pour les Ubers.

## Équipement

- Petits accessoires achetés aux lodges ; tenues gagnées au hasard à chaque médaille d'or, selon le peak.
- **Effets spéciaux, 100 000 $ chacun, peak 3** : Flaming Head, Flaming Hands, Hand Flares, Flaming Board,
  Smoking Board. `combo_vfx.rs` reprend ces flammes : les détacher des tenues et les lier au combo
  (x10 mains, x20 tête, x30 planche), comme prévu par Mode7.
- Planches de 1 000 $ ; spéciales au peak 3 à 50 000 $, et SSX 3000 à 150 000 $.
- Une barre limite le total d'accessoires portés (budget de polygones de la PS2). À prévoir dans les presets.
- Musique : 35 titres, 6 offerts, puis 5 000 $ chacun.
- Collections : dessins, posters, jouets, cartes, vidéos, de 20 $ à 12 000 $. Prix complets dans la FAQ de vix.
