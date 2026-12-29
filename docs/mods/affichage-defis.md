# Consignes des défis : manipulations et flèche de slalom

Demandé par Mode7 le 2026-12-29. Étudié dans le code, rien n'est codé ni vu en jeu.
Les manipulations viennent de `figures.md` et `defis.md` (branche `claude/project-thread-y9z4s8`). Ne
rien afficher pour celles marquées `?`. Liste complète des 88 défis
dans `defis.md` (PR 2) : M = manipulation, F = flèche.

## A. Manipulation sous la figure demandée

But : sous le nom en rouge, une ligne avec les boutons à presser et à maintenir.

- `BEMissionInt_GetMissionText1..3` (0x153c88, 0x153cd8, 0x153d28) : textes d'un défi.
- `Trick_BuildName` (0x116950) : nom d'une figure depuis son identifiant.
- `Trick_GetBonusTrickName` (0x116e08) : nom d'une Monster Trick demandée (table de 24 entrées).
- `HUD_LayoutIconText` (0x1e92a8) et `HUD_DrawIconText` (0x1e95a0) : texte avec images, `@nom` est
  remplacé par une image. Les noms des images de boutons sont à relever sur le disque.
- `beintbagt.rs` : figures équipées par rider, 0x530ec0. À vérifier : si le bouton y est, il faut le
  lire là, car une même figure peut changer de bouton selon l'équipement.

Méthode : reconnaître le nom de la figure dans la consigne, chercher sa manipulation, ajouter la
ligne. Figure inconnue ou bouton incertain : ne rien afficher plutôt qu'une mauvaise aide.

À trouver avec l'ISO : l'appel qui dessine le texte rouge, sans doute lancé par un script du disque.

## B. Flèche de slalom

- `WScriptMan_CheckRiderGate(who, précédente, porte, suivante)` (0x30bfc0) : le script y passe la
  porte à franchir et ses voisines. Réponse : 1 franchie, 0 en approche, -1 ratée.
- Position d'une porte : `RECORD_POINT` de son instance (`wscriptman.rs`, `vector_at`).
- La flèche `PathArrow` du jeu est inutilisable : `Update` (0x396918) et `Render` (0x396920) sont
  vides. Il reste son menu de réglage. Il faut dessiner la nôtre.

Méthode : envelopper 0x30bfc0 (joueur seulement), retenir la porte, dessiner une flèche au-dessus du
rider tournée vers elle. Elle pointe la suivante quand la porte est franchie et disparaît si l'appel
cesse (défi fini, quitté ou relancé).

À vérifier avec l'ISO : quels slaloms utilisent cette fonction, et si elle est appelée en continu.

D'après les FAQ : portes aux défis 21, 30 à 32, 41 à 43, 53 à 55, 68 à 70 ; anneaux aux 11, 12, 50 à 52,
63. À Gravitude, des portes sont derrière des panneaux Out of Bounds : la flèche doit y mener quand
même, et le signalement Out of Bounds ne doit pas la contredire.
Dizzy Spells, Tight Rope Artist et Trick Sergeant : figures à lire dans le jeu, aucun guide ne les donne.

## Réglages prévus

Deux interrupteurs séparés dans F10. Aucun des deux ne touche aux commandes ni à la réussite du défi.
