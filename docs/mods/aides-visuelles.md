# Aides visuelles : Out of Bounds, minimap, flocons

Demandes de Mode7 du 2026-12-29. Rien n'est codé : constats lus dans le code, à vérifier avec l'ISO.

## Sauts au-dessus du vide (Intimidator)

- Le jeu ne connaît pas de « mur » : le rider est replacé quand il **touche** une surface marquée,
  `is_reset_surface` (ligne de `surf_prop.rs`) ou bit 2 des drapeaux de la surface (+0xa).
  `Rider_CheckResetPath` (0x116120) fait le replacement. S'y ajoute une chute trop longue
  (`Rider_UpdateImpacts`, 0x1210b0). Aucune limite haute trouvée pour l'instant.
- Le jeu prédit déjà la trajectoire en l'air (`air_predictor` du rider).
- Proposition : pendant ces sauts seulement, un anneau au sol au point de chute prévu, blanc si la
  surface est sûre, rouge sinon ; et un voile rouge léger sur les surfaces interdites, qui
  apparaît en fondu et s'efface à l'atterrissage.
- À vérifier : le prédicteur voit-il le sol assez loin, et quelles surfaces bordent Intimidator.

## Minimap dans la pause

- Le tracé existe : `TrackPath` et `AiPath` (`race/paths.rs`), des lignes de points avec leur boîte
  englobante. Assez pour dessiner la piste, les raccourcis et le rider vus du dessus.
- Le jeu charge aussi une image de carte par sommet (`FEAsyncManager_RequestPeakMap`, 0x1a3768) :
  fond possible, à examiner avec l'ISO.
- Option « triche », désactivée au départ : flocons et défis. Flocons ramassés :
  `BEMissionInt_IsCollected` (0x1538e8). Leurs positions viennent des scripts du disque, à relever.

## Halo des flocons

- Ce ne sont pas forcément les halos des lampes (`LensFX_DrawFlareQuad`, 0x2e2868 : taille 100, 180
  ou 350 selon la classe). L'objet qui dessine le flocon n'est pas identifiable sans l'ISO.
- Ensuite : halo plus grand et visible de plus loin, sur les flocons non ramassés seulement.
