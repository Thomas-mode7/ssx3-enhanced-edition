---
name: multi-reseau
description: Bac à sable en réseau - plan, choix, étapes, accroches dans le code
---
# Multijoueur en réseau façon bac à sable

Plan issu de la lecture du code (base PS2). Rien de codé ni d'essayé : l'ISO est nécessaire.

Demande de Mode7 (2026-12-29) : en réseau plutôt qu'en écran partagé ; un bac à sable où des joueurs se
retrouvent ou se coordonnent, sur une épreuve ou un sommet.

## Principe

Chacun fait tourner **son** jeu, avec son ISO, sa sauvegarde et sa fréquence d'image. Il envoie l'état de son
rider ; les autres le voient comme une « marionnette ». La session est ouverte : on entre et on sort quand on veut,
sans interrompre personne.

Écarté : l'échange de manettes du jeu PS2 (deux joueurs, simulations identiques obligatoires, chacun attend
l'autre). Le transport d'origine est inactif (`ssx3-game-sys/src/dirtyrpc.rs`).

## Règles proposées

| Sujet | Proposition |
|---|---|
| Joueurs | 6 au plus : le jeu a 6 places de riders (`Ai.riders`), dont 5 pour des acteurs |
| Distance entre riders | sans limite : la montagne est un seul monde (`BAM`), donc un seul repère de positions, et chacun charge sa zone |
| Rider dans une zone non chargée chez soi | caché, mais toujours sur la carte et dans la liste |
| Collisions | aucune au départ : le jeu ignore déjà les acteurs (`Rider_CheckRiderCollisions` 0x107888). Option ensuite |
| Partagé | position, pose, vitesse, figures et score, personnage et tenue, nom, épreuve en cours |
| Propre à chacun | neige, avalanches, objets cassés, flocons, argent, progression, pause, réglages |
| Déconnexion | le rider disparaît après quelques secondes sans nouvelles ; la partie continue |

Se coordonner : liste des joueurs avec leur lieu, repère au-dessus des riders, bouton « Rejoindre », point de
rendez-vous, messages courts tout faits, proposition d'épreuve que chacun accepte ou non.

Épreuve commune : chacun charge, le départ attend que tous soient prêts, puis part à une heure commune.
Le temps et le score font foi **chez celui qui les réalise**, pas selon l'image vue par les autres. À 120 km/h, un
affichage retardé de 100 ms place un rider environ 3 m en arrière. Les CPU ne sont pas partagés : désactivés dans
ces épreuves au départ. Les options qui changent la physique (coup de poing, rails) sont comparées avant le départ.

## Étapes, et ce que Mode7 peut essayer

| # | Contenu | À essayer |
|---|---|---|
| 0 | un second rider rejoue mes positions d'il y a 3 s, sans réseau | un « fantôme » me suit en free ride |
| 1 | deux jeux sur le même PC | voir l'autre rider bouger, le perdre de vue, le retrouver |
| 2 | réseau local, 2 à 6 joueurs, nom, personnage, tenue | rider avec un second PC à la maison |
| 3 | liste, repères, « Rejoindre », rendez-vous, messages courts | se retrouver à un sommet |
| 4 | Internet | inviter un ami à distance |
| 5 | épreuve commune, classement | une course, puis un slopestyle, à plusieurs |
| 6 | collisions et coups de poing en option ; CPU partagés | se bousculer |

L'étape 0 tranche le seul vrai risque : un rider de plus en free ride (modèle, mémoire). Si elle échoue, le reste
du plan change. Les étapes 1 à 3 ne demandent aucun service extérieur.

## Internet (étape 4)

- Recommandé : un code d'invitation et une connexion directe chiffrée, avec relais de secours. Candidat :
  [iroh](https://docs.iroh.computer/about/faq) (Rust), qui annonce environ 9 connexions sur 10 en direct.
- Ses [relais publics](https://docs.iroh.computer/iroh-services/relays/public) sont gratuits, mais limités en débit,
  sans garantie, et réservés au développement et au loisir. Une diffusion large demanderait un relais à nous.
- À dire aux joueurs : une connexion directe révèle leur adresse IP aux autres, un relais voit celle de tous.
- Une liste publique de sessions demande un serveur, de la modération et une protection contre la triche.

## Accroches dans le code

- **Marionnette** : un acteur (`AI_CreateActorRiders` 0x129ff8), avec `is_in_nis` (+0xac4) à 1. Le jeu saute alors
  son animation, son squelette, sa progression en course (`rider_frame.rs`). Modèle à suivre : `Rider_AttachToScript`
  (`rider_24.rs`, état principal 3, sous-état 13), sans le script.
- **Affichage** : `AI_Update` (0x128af0) et `AI_Render` (0x1291e0) ne traitent les acteurs que si
  `Ai.computer_actors_active` (+0x8c) est à 1. Les cinématiques utilisent aussi les acteurs : conflit à gérer.
- **Envoi** : lire le rider local après `AI_Update`. **Réception** : écrire la pose avant.
- **Paquet** : format à nous, versionné : position, rotation, vitesse, os (`cAnimModel::bones`, position et rotation,
  32 octets par os), drapeaux d'effets. Ne pas envoyer l'état de replay (`RiderBase_SaveState` 0x111ac0) : il dépasse
  2 Ko par image, et sa relecture (0x111d98) écrase relations, chemins et compteurs locaux, et suppose les surfaces chargées.
- **Débit** : 20 envois par seconde, os compressés. Estimation, avec environ 60 os : 0,4 Ko par envoi, 8 Ko/s vers
  chaque joueur, 40 Ko/s à six. À mesurer.
- **Fluidité** : interpoler avec environ 100 ms de retard ; ne pas interpoler un replacement ou une téléportation.
- **Threads** : le réseau dans son propre thread, échange par file ; ne jamais bloquer une image.
- **Sécurité** : toute donnée reçue est vérifiée (taille, valeurs finies, index) avant d'aller en mémoire du jeu.
- **Rejoindre** : même zone, `Rider_Place` (0x11d660) ; autre zone, `SectionMan_RequestEvent` (0x22cea8) d'abord.
- **Départ commun** : `Ai.countdown_ticks_left` (+0x1c), compté en ticks : passer par une heure commune.
- **Deux jeux sur un PC** : une carte mémoire et un journal chacun (`SSX3_MEMCARD`, `SSX3_LOG`), son coupé sur l'un
  (`SSX3_AUDIO=0`). Vérifier que la manette ne pilote pas les deux fenêtres.

Emplacement : `crates/ssx3/src/mods/` sur `directors-cut`, réglages dans l'overlay F2, désactivé par défaut.

## À vérifier avec l'ISO

1. Mémoire : 32 Mo comme sur PS2, et le free ride ne prévoit aucun autre rider. Combien de modèles tiennent ?
2. Un acteur créé hors épreuve se charge-t-il, avec la tenue voulue ?
3. Nombre d'os, et traces, ombres et sons d'un acteur (certains sons testent `is_human` et `is_local`).
4. Qui d'autre se sert des acteurs en free ride (cinématiques, missions) ?

Ne jamais envoyer ni committer de données du jeu. Lié : `ia-adverses.md`, mode Winter Games.
