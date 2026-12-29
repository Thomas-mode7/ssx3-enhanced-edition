# Unlocks: hidden riders, outfits, codes

Sources, reworded: vix v1.6 and gondee v1.0 (PS2), E. Robertson v0.1 (GameCube). Not checked in game.

## Hidden riders (20)

These are skins: attributes and Ubers of the chosen rider, with no voice and no accessories.

| Rider | Condition | Code |
|---|---|---|
| Brodi | $20,000, peak 1 | zenmaster |
| JP | $20,000, peak 1 | - |
| Marisol | $20,000, peak 1 | - |
| Eddie | $40,000, peak 2 | worm |
| Luther | $40,000, peak 2 ($20,000 according to gondee) | bronco |
| Marty | $40,000, peak 2 | back2future |
| Seeiah | $40,000, peak 2 | - |
| Hiro | all trading cards | slicksuit |
| Svelte Luther | all toys | notsosvelte |
| Stretch | all posters | windmilldunk |
| Bunny San | all artwork | wheresyourtail |
| Jurgen | all peak 1 goals | brokenleg |
| Snowballs | all peak 2 goals | betyouveneverseen |
| NW Legend | all peak 3 goals | callhimgeorge |
| Cudmore | peak 3 earnings goal | milkemdaisy |
| Churchill | peak 3 freestyle goal | tankengine |
| Unknown Rider | peak 3 race goal | finallymadeitin |
| Canhuck | peak 3 exploration goal | greatwhitenorth |
| Gutless | a medal in every event | boneyardreject |
| Far East Myth | 100% everywhere | - |

## Reward codes (Options, Cheats)

| Content | Code |
|---|---|
| All boards | graphicdelight |
| All peaks | biggerthank7 |
| Lodge accessories, peak 1 | shoppingspree |
| Playlist songs | djsuperstar |
| Artwork / posters / toys / cards / videos | naturalconcept / postnobills / nogluerequired / gotitgotitneedit / myeyesaredim |

Lead for `progression.rs`: the game already has these global unlocks. Finding the functions called by
`graphicdelight` and `shoppingspree` avoids writing progression by hand. No known code for the Ubers.

## Equipment

- Small accessories are bought at the lodges; outfits are won at random with each gold medal, by peak.
- **Special effects, $100,000 each, peak 3**: Flaming Head, Flaming Hands, Hand Flares, Flaming Board,
  Smoking Board. `combo_vfx.rs` reuses these flames: detach them from the outfits and tie them to the combo
  (x10 hands, x20 head, x30 board), as planned by Mode7.
- $1,000 boards; special ones on peak 3 at $50,000, and SSX 3000 at $150,000.
- A bar limits the total of worn accessories (PS2 polygon budget). Plan for it in the presets.
- Music: 35 songs, 6 given, then $5,000 each.
- Collections: artwork, posters, toys, cards, videos, from $20 to $12,000. Full prices in vix's FAQ.

## Credits

The facts in this note come from the work of these GameFAQs authors:

- [Game Checklist](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26740) by **vix** (v1.6, PS2)
- [SSX 3 Complete FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460) by **gondee** (v1.0, PS2)
- [FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26459) by **Erick Robertson (Vir4030)** (v0.1, GameCube)

Inside the Complete FAQ, the accessory list is by FishEye.
