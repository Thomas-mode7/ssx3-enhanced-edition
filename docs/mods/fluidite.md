# Fluidité : idées et constats

État au 2026-12-29, lu sur `main` (88b3d8a). Rien n'est encore codé. Le jeu n'a pas
été lancé (il faut l'ISO) : les constats viennent du code, les gains restent à mesurer.
Voir aussi `controles.md` (coup de poing, rails) et `aides-visuelles.md` (Out of Bounds,
minimap, flocons).

## Déjà en place, à ne pas refaire

- 60/120/144/240 Hz réels sans interpolation (`SSX3_TICK_HZ`), pacer verrouillé sur l'écran
  quand la fréquence du jeu en est un multiple ou un sous-multiple.
- Rattrapage si la machine est trop lente, son sans coupure (`SSX3_CATCHUP`).
- Shaders précompilés et gardés entre deux lancements ; compilation de secours en arrière-plan.
- Saut des vidéos d'intro (`SSX3_SKIP_MOVIES=1`), messages de carte mémoire raccourcis.
- Démarrage direct dans une épreuve (`SSX3_EVENT`), sans titre ni menus.

## Demandes de Mode7 (2026-12-29)

**A. Plus de cinématique avant l'épreuve.** Le rider prend place, coupure sur l'écran qui annonce
l'épreuve, Croix, compte à rebours. C'est déjà l'ordre du jeu, avec la cinématique en trop :

| État du jeu | Rôle | À faire |
|---|---|---|
| 1 `PreRaceLoad` | charge les riders, puis joue la cinématique (liste de scripts 0) | la sauter |
| 2 `PreRaceMenu` | écran d'annonce, monde figé, attend Croix | garder |
| 3 `Countdown` | compte à rebours puis départ | garder |

- Point d'accroche : `pre_race_wait_scripts` dans `ssx3-game-fe/src/festatesskip.rs` (0x2343b0,
  phase 3), qui lance la liste 0 puis attend sa fin. Ne pas sauter la suite de la fonction :
  c'est elle qui place les riders (`AI_RESET_RIDERS_DEFAULT`) et passe la main.
- Passer par le saut prévu par le jeu, `ScriptList_SkipCurrent` (0x276f48,
  `ssx3-game-scripter/src/datamanager.rs`), qui arrête proprement scripts et vidéos. Il refuse les
  scènes marquées non passables (bit 0 du contrôle).
- Effort : petit. Remplace la partie « survol » de l'idée 10.

**B. Plus de discussion avec le boss de chaque sommet.** Probablement le même système de listes de
scripts, mais la scène n'est pas identifiable sans les données du disque. Avec l'ISO : journaliser
`ScriptList_AddChoice` (0x275ed0 : catégorie, script) en allant au boss, puis sauter cette entrée
seulement. Vérifier que le défi et la progression se déclenchent encore après le saut.
Effort : petit à moyen.

**C. Consignes et demandes du 29/12, 16 h 18** (rien de codé, sauf la règle Legacy / New)

- **Le retour en piste par Select ne change pas.** L'idée 2 ne touche que le redémarrage d'épreuve.
- **Tout ce qui touche aux commandes a une option Legacy / New** (fait pour `controles.md`, à faire
  pour l'idée 4).
- **Plus d'écran de chargement avec l'animation M-Comm** (`festateloadscreen.rs`) : le remplacer par
  un fondu, en gardant les vraies attentes de lecture.
- **Plus de splash screens** : les vidéos ont déjà `SSX3_SKIP_MOVIES`, à activer d'office.
- **Plus de cinématiques d'annonce de nouveaux sommets** : même outil que A, scènes à relever avec
  l'ISO.
- **Save/Load instantané dans la pause**, à la place de l'écran Memory Card. Le jeu sait déjà
  construire et relire le profil avec contrôle d'erreur : `BESaveInt_BuildProfileSave` (0x152950),
  `BESaveInt_LoadProfileSave` (0x152de0). L'écrire dans nos propres fichiers, sans toucher à la
  carte mémoire d'origine, qui reste importable.
- **Attributs achetés dans la pause** : `BEEconInt_BuyAttribute` (0x150c20) gère prix et plafond. Le
  lodge devient décoratif.
- **Plus de points d'interrogation M-Comm ni de notifications** : les messages passent par
  `MessageCenter_*` (`ssx3-game-fe/src/fepopups_4.rs`). Icônes sur la piste : à relever avec l'ISO.
  Vérifier qu'aucun message ne débloque une épreuve.
- **Create A Rider au début** : rider, équipement, prénom. Bases : `BENewPlayerInt_SetName`
  (0x146f40), `cKeyboardPopup_*` (clavier), `cFEStateCharSelect_*`. C'est un des riders du jeu
  habillé et renommé, pas un nouveau visage.
- **Navigation des menus** : à détailler avec Mode7 écran par écran.

## Priorité 1 : gros effet, petit chantier

| # | Idée | Constat dans le code | Effort |
|---|---|---|---|
| 1 | **Textures HD chargées en arrière-plan** : garder la texture d'origine affichée jusqu'à ce que la HD soit prête | `Renderer::texture` (`ssx3-gfx/src/lib.rs`) lit le PNG, le décode et calcule les mipmaps pendant le rendu, à la première apparition. Mesuré dans le cloud, par texture : 4 ms en 512², 19 ms en 1024², 83 ms en 2048². Une image à 60 Hz dure 16,7 ms | moyen |
| 2 | **Redémarrage instantané** (maintenir un bouton) et attentes fixes retirées | `ssx3-game-main/src/gamestate.rs` : au moins 2 s au redémarrage (`GameStateRestartRace_Update`, 120), au moins 3 s au changement de pic (`overlay_step4`, 180). Garder les vraies attentes de chargement qui les accompagnent | petit |
| 3 | **Avance rapide pendant les chargements** : ne plus attendre l'horloge | La lecture des fichiers est déjà immédiate (`native_files.rs`), mais les boucles de chargement avancent d'un pas par image du jeu (`gameloadjob.rs`, `cx.sleep(1)`), donc au rythme de l'écran. À traiter : le son pendant l'avance rapide | moyen |
| 4 | **Latence réduite** : option « 1 image d'avance » | `present.rs` garde la valeur par défaut de wgpu, 2 images. Passer `desired_maximum_frame_latency` à 1 ; risque de saccades sur machine juste, donc en option Legacy / New | petit |
| 5 | **Fréquence automatique** selon l'écran, à l'installation et au changement d'écran | La fréquence de l'écran n'est lue qu'à l'ouverture (`ssx3/src/lib.rs`, `resumed`). Le jeu démarre à 60 Hz : sur un écran 144 Hz les images tombent irrégulièrement | petit |

## Priorité 2 : moins d'interruptions

| # | Idée | Constat | Effort |
|---|---|---|---|
| 6 | **Téléportation sans chargement dans un même pic** | L'état 15 `WarpToEvent` place déjà le rider sur un repère avec un fondu de 1 s. Le brancher sur la carte ; changer de pic demande un vrai chargement | moyen |
| 7 | **Reprise directe** : relancer le jeu là où on l'a quitté | `event_boot.rs` sait déjà sauter le titre et les menus, mais avec le profil par défaut : il faut y ajouter le chargement de la sauvegarde | moyen |
| 8 | **Boutique et sauvegarde dans la pause**, plus de détour par le lodge | `BEEconInt_BuyAttribute` (0x150c20) fait l'achat ; écrire via les fonctions de sauvegarde du jeu | moyen |
| 9 | **Sauvegarde automatique** après chaque épreuve, avec copie de secours | Écriture par `ssx3-mc` ; jamais pendant la course | moyen |
| 10 | **Tout passer d'un bouton** : hélico, survol, carte de course, podium | `event_boot::pad_buttons` appuie déjà à la place du joueur sur le survol et la carte de course | petit |
| 11 | **Point de retour** en Free Solo : poser un repère, y revenir aussitôt | Même mécanisme que l'idée 6 (`Rider_PlaceAtMarker`) | moyen |

## Priorité 3 : confort et marge de performance

| # | Idée | Constat | Effort |
|---|---|---|---|
| 12 | **Vibrations de la manette** | Le jeu calcule encore la force (`Player_PulseRumble`), mais rien ne la transmet à la manette dans le front end | petit |
| 13 | **Résolution dynamique** : baisser la 3D quelques instants plutôt que perdre des images, HUD net | Demande de séparer la 3D et le HUD (`docs/investigation/native-upscaling.md`) | gros |
| 14 | **Préréglages selon la machine** (NUC, PS5 Linux) avec courbe des temps d'image dans l'overlay | L'overlay affiche déjà des compteurs dans la console : images répétées, rattrapages, trous audio | petit |
| 15 | **Vulkan de préférence sous Windows** | Le cache de shaders du pilote n'existe dans wgpu 31 que pour Vulkan, pas pour DX12. À comparer sur le NUC avant de l'imposer | petit |
| 16 | **Textures compressées (BC7)** pour les packs HD | Tout est envoyé en RGBA8 : environ 4 fois plus de mémoire vidéo que BC7 | moyen |

## Pièges

- La section 5 du CLAUDE.md (LOD x6, `z_far` x4) va contre la fluidité : la mesurer sur chaque
  machine, et baisser d'abord ces réglages si le jeu ralentit.
- Avance rapide et rattrapage changent le nombre de pas de jeu : désactivés pour les replays et
  les tests, qui exigent une RAM identique.
- Une sauvegarde d'état brute de la mémoire (« save state ») est à éviter : une partie de l'état
  du jeu vit maintenant en Rust, hors de la RAM PS2.

## Mesurer avant et après

Même course (`SSX3_EVENT=ARA1`), 60 puis 120 Hz, avec et sans pack HD : images les plus lentes
(1 % et 0,1 %), « repeated images » et « catch-up VSyncs » de la console, durées de lancement,
de redémarrage et de changement de pic.

## Ordre conseillé

A, 2, 4, 5 (rapides), puis 1 avant d'installer un gros pack HD, puis 3 et B dès que l'ISO est là. Les idées A, B et 6 à 10 vont dans
`qol.rs` (jour 2 de la roadmap).

## D. Save/Load et attributs en pause

Codé (`mods/saves.rs`, `SSX3_QUICK_SAVE`), pas encore essayé en jeu : menu pause ouvert, F5 enregistre
la carrière du joueur 1, F9 la recharge.
- Même format que la carte mémoire : `BESaveInt_BuildProfileSave` (0x152950) et `LoadProfileSave`
  (0x152de0, vérifie la somme de contrôle). Le bloc de `BELibrary_WriteSaveData` est celui des
  replays, pas la carrière.
- Fichier `quick-save.profile` à côté de la carte, jamais dedans. Avant un chargement, la carrière en
  cours est gardée dans `quick-save.before-load`.
- La carrière seule est rechargée, pas la position sur la piste ni l'épreuve en cours.
- À faire avec l'ISO : des entrées dans le menu pause et un message à l'écran (pour l'instant, le
  résultat n'est écrit que dans la console) ; vérifier l'argent et la tenue après un chargement.

Attributs : l'achat complet tient dans `BEEconInt_BuyAttribute(self, joueur, rider, attribut 0 à 6)`
(0x150c20). Elle vérifie l'argent et le maximum (55), puis débite. Prix : `GetAttributeCost` (0x150e50).
Il reste à poser un écran d'achat dans la pause (modèle : `cFEStateBuyAttrib`, 0x1f4728), avec l'ISO.

Règle (Mode7, 2026-12-29) : pas d'achat pendant une épreuve ou un défi, seulement en balade libre.
Le rechargement du rider ne semble pas nécessaire, à confirmer avec l'ISO :
- la glisse, le boost, les figures et les chocs relisent les attributs à chaque calcul
  (`BECharInt_GetAttribNFactor`), dans la table active 0x535538 ;
- l'achat n'écrit que la copie sauvegardée (+0xbdf), puis appelle une fonction virtuelle de `BECharInt`.
  Sans doute `BECharInt_Reset` (0x148098), qui recopie la sauvegarde vers la table active. La table
  virtuelle est dans l'exécutable : sans l'ISO, ce lien reste une supposition.
Même règle à prévoir pour F9 : pas de chargement pendant une épreuve ou un défi (pas encore codé).
