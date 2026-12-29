# Bugs et exploits connus du jeu d'origine

Source : FAQ de gondee v1.0 (26460) et ses Monster Tricks v1.0 (PS2), reformulées. Non reproduits.
Corriger un exploit change l'équilibre du jeu : à proposer en option, pas d'office.

| Bug | Où | Déclenchement et effet | Avis |
|---|---|---|---|
| **Blocage du jeu** | Snow Jam | sortir du monde puis Select trop tard : réapparition hors de l'épreuve, le jeu fige | à corriger |
| Trou dans la limite | Snow Jam | après la petite fosse, avant le rail bleu : la butte aux arbres à droite permet de sauter la limite. Chute sans fin ; Select après 12 à 14 s replace plus loin | à corriger avec le précédent |
| Affichage de la progression | Snow Jam | pendant cette chute, le pourcentage avance de 24 % à 30 % | même cause |
| Select qui fait avancer | Ruthless Ridge, Ruthless, Intimidator, Gravitude, Metro-City | à certains endroits, le replacement est en avant | ne pas toucher : Mode7 veut le Select d'origine |
| Temps en l'air par Select | défi 82 (Much-2-Much) | Select répété : chaque retombée compte dans les 23 s | ne pas toucher (Select) |
| Grinds comptés plusieurs fois | défis 25 à 27 et 64 | sauter et retomber sur le même rail compte un objet de plus | option |
| Même sac compté plusieurs fois | défis 77 à 79 | rester près d'un seul sac suffit | option |
| Points sans risque | défis de score sans chrono | press en rotation, handstand ou 180 sur place | option |
| **Smurphy Trick** | freestyle | Monster Trick, courte pause, puis 180 ou autre Monster Trick : bonus complet malgré la répétition | **à conserver** en Legacy, sans effet en New (Mode7) |
| 180 compté double | barrières | un 180 vaut aussi « 180 to rail » ; x3 avec un nose press | option |
| Wired 180 | rails | saut et direction en rythme pendant un nose press : x5 ou plus par réception | option |
| Combo par press répétés | rails | basculer vite le stick droit : des centaines de petites figures (826x cité) | option |
| Rotation plus rapide en tapotant | en l'air | la correction automatique finit le tour plus vite que la rotation normale | garder |
| Réception sans ralentissement | course | press ou Croix maintenue à la réception évite l'animation | garder |
| Prewind impossible à annuler | au sol | une fois Croix tenue, il faut sauter | option Legacy / New |
| Poussée contre un rival | course | frapper au moment de son coup donne boost et vitesse | garder |
| Caméra instable | Schizophrenia | dans les pipes latéraux, surtout vers les 2/5 de la descente | à examiner |

Les trous et les raccourcis par Select sont interdits pour les records de Twin Galaxies.

## Pénalité des figures répétées (décision de Mode7, 2026-12-29)

Le Smurphy Trick, qui la contourne par un input supplémentaire, est la base de l'expérience de
scoring : il reste actif par défaut. Réglage demandé, pas codé :

- **Legacy** (par défaut) : pénalité et contournement d'origine.
- **New** : le Smurphy Trick est sans effet, une figure répétée est toujours pénalisée.
  Deux Monster Tricks identiques dans le même saut : la seconde est pénalisée.
