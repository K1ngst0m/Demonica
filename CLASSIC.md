# Classic preview

Demonica runs the US edition of Strange Journey Redux. The experimental campaign reads selected rules and artwork from a second US cartridge image. The original DS game, DS saves and the complete DS ruleset are outside the current preview.

Use your own decrypted US Redux game and an untrimmed 128 MiB US Strange Journey dump (BMTE). Replace the example paths with local files.

```sh
demonica --game redux.3ds --ds strange-journey.nds --verify
demonica --game redux.3ds --campaign classic-preview --ds strange-journey.nds --data preview
```

## Keeping progress separate

The first launch defaults to Redux. Later launches use your saved campaign selection. The default data directory has a separate subdirectory for each campaign. If you use `--data`, give Classic preview its own directory and include `--campaign classic-preview` when playing or managing backups. Back up the complete profile, including hidden files. A portable copy of the `user` directory must include its hidden campaign marker.

Demonica rejects a mismatched profile. Unmarked legacy saves count as Redux. Leave the marker in place and reopen a save with the original campaign. There is no save conversion. Experimental rules may change as more behavior is verified.

## Switching artwork

Supply `--ds` with either campaign and press **F8** or **click the left stick** during play. Start with `--art ds` to see DS portraits immediately. This shortcut lasts for the session and leaves the save untouched. To remember your preference, open settings with **F6** or **LT + Start** and choose **Artwork**. For instance, keep an existing Redux profile with its original gameplay and start with DS art using

```sh
demonica --game redux.3ds --ds strange-journey.nds --art ds --data my-redux-profile
```

DS artwork requires Vulkan. If the desktop starts in software rendering mode, it uses Redux artwork for that session. Your campaign and saved artwork preference stay in place. Explicit texture packs, replays and headless runs still require Vulkan for replacement textures.

The protagonist’s face and gold collar come from his DS status card. Demonica also uses 299 DS status cards for demon portraits, including Pixie and Knocker. These appear on the status screen, party cards and battle results. Redux supplies the silhouettes and any parts outside the cards, including the protagonist’s suit and helmet. Unmatched poses keep their Redux art.

DS artwork covers selected poses of Gore, Jimenez, Zelenin, Lucifer, Mastema and Bugaboo. DS has a single expression for each replaced pose. The communicator also shows DS portraits for selected calls from Gore, Jimenez, Zelenin, Arthur, Jack’s Squad and the Strike Team. The switch covers 26 item illustrations, including rare forma and the four Cosmic Eggs, and the council chamber. The frame stays in place, and calls with signal interference retain their Redux effects. For 52 full-body poses, the DS colors follow the original Redux silhouette and shadow. Distinct action poses keep the Redux animation. The switch also covers 324 small character icons, including Morax, Mithras and Ouroboros on the party strip and reserve list. These keep their original 32×16 frames. In battle, 87 sprite sheets including Slime and Knocker use the DS palette. The color changes are subtle. Motion, outlines and shadows keep the Redux layout. Other characters, costumes and scenes retain their Redux appearance. The original dialogue timing, language and controls remain in effect. The reference display (`--console`) uses original textures.

Press **F7** or click the right stick to toggle your texture pack. If it replaces the same portrait as the DS artwork, your pack takes priority. Turn it off to see the selected DS or Redux artwork without restarting.

## What changes in this preview

- The two Orias encounters, Gore's part in the first encounter and the scripted Bifrons encounter use selected DS base stats.
- The preview imports selected parameters of 60 skills. Fourteen have different MP costs, including Ice Breath (19 MP) and Megido (20 MP). The remaining differences are in battle parameters such as spell power. BC Shot, Randy Shot, Rock Bullet, Say Goodnight and Terror Shot use the DS base ailment rate of 75. The actual chance depends on the target. Only a subset has been checked during combat.
- Heal spots on Antlia 1F, B1F and B2F charge the full DS rate. Redux gives a 50% discount there.
- Three encounter pools used on Antlia 1F and B1F use DS weights. The Tangata Manu and Angel pairing drops out of these pools. The story can still force a different pool. Other maps that share these pools also use the new weights.
- In Enemy Search battles, 21 species including Kinmamon, Garuda and Mamedanuki contribute no base EXP, as on DS. Increasing the EXP multiplier still gives zero for those enemies. Other enemies in a mixed group keep their EXP, and Macca rewards are unchanged.
- Ten enemy scripts use DS skill choices. Asura can use Concentrate, and the first Ouroboros fight uses Dekunda for a turn that previously called Dekaja. The second form is unchanged. Samael, Tzitzimitl and Black Rider use Megidola in place of Megidolaon. Zhu Yin uses Megido in place of Megidola. Mot, Enemy Search Trumpeter and the scripted Alilat encounter use the 60 MP version of Megidolaon. The scripted Seraph encounter uses the 70 MP version of Big Bang. These four changes preserve spell power.
- Ares, Morax, Mithras (Lv25), Horkos, Asura, Ouroboros, Tiamat, Maya and Mastema use their DS innate skill lists. Loading an earlier preview can refresh their default Compendium skills when you next save.
- The preview reads eight physical and elemental affinities for 23 matching party and battle records. This includes Dis, Erthys, Maya and the four Riders. The Erthys fusion preview and saved status page now show no wind weakness. The damage multiplier and weakness marker can change independently. Individual encounters still need testing.
- Classic restores 196 ailment affinities across 100 species in both party and encounter data. Alraune is weak to Charm and Catoblepas is weak to Stone and Fear. Kin-Ki loses its Stone immunity. Recruitable Morax and Moloch lose their Fear immunity. Their boss encounters keep their original resistances.
- Reserve demons earn battle EXP only with **Watchful** or **Vigilant**. Watchful grants 25% of the protagonist’s award and Vigilant grants 50%. The two stack. Each share rounds down separately, with a minimum of 1 if the protagonist earned EXP. Boost applies after this calculation. Previously earned levels and EXP stay in place.
- New parties start with 8 demon slots. The Bootes and Carina briefings raise the limit to 10 and 12. Earlier preview saves keep any larger capacity they already earned.
- The preview reads strength and power for 41 swords, plus defense or affinity changes for 7 vests. Heat Knife has 23 power at the original price of 860. Redux item numbers, recipes and animations stay in use. Plain Ring adds 1 to both maximum HP and maximum MP. Spell Ring regains its DS ailment resistance. Gun equipment stats and unmatched equipment keep their Redux parameters.
- Amrita Soda costs 10,000 Macca and sells for 5,000. Amrita Shower costs 25,000 and sells for 12,500. Both price pairs come from the DS cartridge.
- Eleven Sub Apps use their DS development prices. HP Recover II costs 2,000 Macca and Nurse costs 4,500. The Lab still uses Redux unlock conditions and offers the additional Redux apps.
- Morax special fusion uses Oni, Melchom and Itsumade. Morax starts with Bobasma, Rampage and Counter. Ace Source offers Hamaon, Bufudyne and Life Bonus. Horkos Source has one fixed skill, Life Surge. Previously awarded bonus skills stay in place.
- Once a demon is fully analyzed, it gives its first Source when it levels up in battle. Reaching full analysis and leveling up in the same battle counts. Classic keeps the Redux check for level 99 demons so they can still give a first Source. Existing Sources and repeat gifts are unchanged.
- Ten skills use their DS ranks. This can change fusion choices, the odds of receiving a bonus skill from a Source and the Compendium price of a demon with a non-innate skill, even on an earlier save. For example, Megidolaon moves up one rank and Void Nerve moves down one.
- During a skill change, rank 13 can stay at 13 or rise to 14. Rank 14 stays at 14. Classic adds a safeguard beyond the DS rules. If the demon already knows every possible replacement at the selected rank, the game skips that offer to prevent a duplicate skill.
- The Demon Co-Op and Records tutorials use DS trigger locations. After both Bootes beacons the party can return to the ship without the Redux ambush.
- On that route, Carina 3F skips the Alex pursuit. Walk north through the second gate to the Shift Point, scan and choose **Type A** to enter Sanctum A. A Standard party reached the southwest terminal and reloaded there with Phase A still active.
- In Delphinus, the two infected crew members use their original DS appearance. Use the **MK Gun** on both before rescuing Jimenez. Look in the southwest corner of 1F and on the east side of 2F, one step past the conveyor. Both rewards expire at the rescue debriefing. The party returns directly to the command room, and the next meeting with Gore retains both choices and the scripted battle.
- The Fornax briefing leaves the party in the command room and skips the trip to the deck for an 18-slot upgrade. A Standard party accepted **Fornax's Exotic Matter** there and reloaded with all 12 slots intact. Earlier saves with limits of 15 or 18 kept those limits. You can decline Terry's offer and accept it later. After the first visit to Jack's Squad HQ, the deck skips an extra conversation about Alex. The Standard party returned to Fornax, defeated Orcus and received the distress call back on the ship.
- Save before meeting Gore on Horologium B9F if you want to try different routes. The available answers depend on your alignment when you meet him. A strongly Law or Chaos character can already be locked into that route.
- On Neutral, the Bootes warhead and the second Cosmic Egg are both awarded after winning the fight on 7F. One Classic party finished the Neutral route, switching from Standard to Casual before the final battle with 8× EXP and Macca enabled. The Linux preview replayed both forms of Mem Aleph and wrote the same clear save. All three carryover choices reached the command room on a second cycle with 12 slots, including after saving and reloading.
- Law and Chaos endings remain unverified. The Law door has only passed script comparisons. In an isolated test with a Redux save and the translated B9F event, the Chaos door led directly to Mem Aleph. After a field save and cold reload, the party returned to the ship with **Reach the Vanishing Point** active.

Other systems still use Redux behavior, including difficulty settings and additional features. A mod that replaces translated files or the checked encounter and event dependencies can prevent startup. Disable the conflicting mod in this profile. Cheats can change battle and story outcomes.

## Finding Visualizer A in Delphinus

From the east terminal on 4F, walk four steps west and one north. Use **Forma Search** on that square, then return to the Lab. Visualizer A outlines the walls in dark areas. You can also see the wireframe during battles there.
