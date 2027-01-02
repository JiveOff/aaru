# Rotation and gcsim

How attacks become `N1`, `E` or `Q`, and how far the gcsim export is from the game.

## How the rotation is read

- `N1`–`N9` hits of a string, `C` charged or aimed, `P` plunge, `D` dash, `J`
  jump, `E` skill, `Q` burst. `2N5` is N5 twice; `N5CD` sticks together; ` > `
  separates characters.
- A melee hit carries the hash of its animation event (`HIT_EVENT`). A hit from an
  ability carries a "place" (`HIT_ABILITY_PLACE`): the low 3 bits give the type
  (3 = modifier), the next 6 the modifier's rank in ASCII order. Projectiles are
  named by gadget type.
- `FORMS` in `tools/build_steps.py` lists forms whose attacks live in the skill
  file. Anastasya's ranks are shifted by 2, because two entries are missing from
  the public data. `STANCES` does the same for shots, by the effect that fires
  them, and `N` alone counts the shots that look the same (Clorinde).
- Aimed shots come from `Avatar_*_ShootArrow_Aiming`.
- Some presses drawn as a skill only move the character: the sprints of Mizuki (in her drift),
  Iansan, Sandrone and Vesna, those of Ayaka and Mona, the special jumps. `tools/build_gear.py`
  leaves them out, by their cost in stamina or their name. Mizuki's were counted as more skills
  up to 0.1.6; they are also left out of the saved fights when they are opened.
- `hE`, a held skill: the press itself (`[cast]`) is the same as for a tap. What tells it
  comes 0.1 to 0.4 s later, in the reports of effects (`[effect]` in `protocol.toml`):
  some steps only follow a hold. `data/holds.toml` lists them, built by
  `tools/build_holds.py` from their names in the game data. Seen on 2026-12-28 with one
  hold each: Skirk, Yelan, Nahida and Mavuika. The others in the table are guessed from
  names. Whoever is missing from it always shows as `E`. Yelan's release is sent as a
  press of skill 10609, which is ignored. Varesa is not in the table: her held skill goes on
  as a sprint, whose motion is that of a dash. Seen once, 209 ms after the press, when a tap
  cannot be followed by a dash before about 600 ms: under 400 ms, it is the skill (`onrushes`).
- What a button does comes from its place in the character's talents, not from its icon: the
  icons of the skill and the burst are swapped for the Cryo and Dendro Travelers. Only the
  variants, which have no place there, are told by their icon (`casts` in
  `tools/build_gear.py`).
- Presses of one skill less than 1 s apart count once: the game sends a mashed button too,
  every 140 to 325 ms. Unless the game's data (`casts` in `data/gear.json`) says that the
  skill can be used again that fast (`Presses` in `crates/aaru-core/src/export/gcsim.rs`, no list of characters):
  several charges, and a pause of 0.35 s before the press; another skill, with a cooldown
  and an icon of its own (`follows`), 0.4 s after the first, unless it was held; the same
  number without a cooldown, once the effect named in the data has hurt, 0.5 s after. When
  that effect is thrown, as Clorinde's lunges (skill 10983, 0.36 s apart at least), one use
  for each thing thrown that hurt (`threw`): a lunge in the void among mashed presses is
  not told. The game does send it (message 6247, effect 9 of Clorinde: steps 9, 11, 8 and
  10 at each lunge), but saved fights do not keep these steps.
  A skill of which the game itself counts the taps (`taps`, only Linnea's, who feeds Lumi)
  counts each press, however close: 190 then 110 ms apart in a tester's fight, 2027-01-02.
  Her taps are not always sent: in their fight at 280 FPS, only the first skill was.
  Seen on fights: Yae Miko (as many as her totems), Nefer, Odette, Anastasya's three stages
  when the others thaw (skill 11498), Flins. Not told: several charges spent by mashing,
  charges given by a constellation, and a second press whose number has no cooldown, such
  as Keqing's: Kazuha's plunge looks the same.
  Durin's second skill has no cooldown either, and the same shape as Kazuha's plunge: his two
  numbers are in `rotation.rs`. 11233 is the skill button (`2E`), 11234 the attack button
  (`EN`). The first is seen on fights, 141 to 235 ms after the skill; the second was only seen
  mashed with the first, and which one the game then keeps is not known.
- `W`, a walk cancel, and `DW`, a dash walk: `run` in the game's own state of the
  character (`[motion]`, kept in `Fight::motions`) for less than 0.6 s (`WALK_MS` in
  `crates/aaru-core/src/export/gcsim.rs`), right after an attack or a dash and right before the next action. A run
  that does not start the string again (N4, run, N5, seen once with Skirk) is not one. The
  state changes even for a few hundredths of a second, but a key held during an attack
  only shows once the attack lets go: whoever always holds it gets a `W` at the end of a
  string cut that way, which the packets cannot tell from one that was meant. **Never
  checked against a run whose walks are known**, neither rule nor 0.6 s. The run to check is
  a tester's, 2026-12-29, but its export has no motion: `N2Q 2N2DW N3W 2N2DW N3W N2DW N2CDW
  N2DW N3W N2DW N2CDW N3`. To look at one: `analyze <file> --walks x`. Hidden by
  default: a switch beside "Copy for gcsim" shows them in the rotation, the
  timeline and the overlay (`Settings::show_walks`). The exports always have them.
- Read in the game data but not checked in game (2026-12-27): Danica, Mualani,
  Wanderer, Clorinde, Chasca, Ifa and Kinich after their skill, and every aimed
  shot. Xilonen's `E` then `N2` was seen right in game by the maintainer. If attacks are still missing, suspect shifted ranks first.
- Kinich circles faster than the 1 s (`SAME_MS` in `crates/aaru-core/src/export/gcsim.rs`) that separates
  two identical attacks: several loops count as one.
- Time away from enemies counts beyond 8 m (`FAR` in `crates/aaru-core/src/combat/fight.rs`).

## The gcsim gap

The export used to give far more DPS than the game (217k against
174k, 239k against 140k). With the fixes below, a clean real fight is within 4%
(246k against 236k), which crit luck alone can explain. The old fights cannot be
replayed, so how much each error weighed there is unknown. What was found, on
2026-12-27, against gcsim itself:

- the export is faithful: a fight simulated by gcsim, fed to `gcsim::config` as
  if it had been recorded, then simulated again, gives the same DPS within 0.2%;
- bosses used to be exported as freezable, worth 2 to 8% too much with
  cryo teams. Fixed with `freeze_resist`;
- `CAST` is sent on every press, and the export ignores energy, so a burst
  pressed without energy was simulated for free. The maintainer does mash it. Such
  presses are now left out when the character's burst dealt damage elsewhere in
  the fight but not after that press (`failed_bursts` in `crates/aaru-core/src/export/gcsim.rs`). Bursts
  that never deal damage are kept as before, and so are variants such as the one
  Skirk uses in her stance (skill 11147, not 11145).

A first real fight with these fixes (2026-12-27, Stygian Onslaught, Chimeric
Shellspinner, 47 s, Skirk, Furina, Escoffier and Vodyanitsa) gave 226k in game
and 207k in gcsim. Furina and Vodyanitsa match, and two best hits match exactly:
Escoffier's burst (160,088) and Skirk's (537,977). So gear, buffs and resistances
are right. What is left:

- Skirk had held her skill before that burst, exported as a tap, which gcsim then
  skipped. Now exported as `skill[hold=1]`. Fights recorded before
  `Cast::held` only tell it when her burst follows and deals damage (`hold_skills`);
- a fight that ends on a burst is unreliable: a third of a second of drift decides
  whether gcsim counts hits worth 500k each (214k with the exact duration, about
  264k if all of them land). Compare on fights that end otherwise;
- on that fight gcsim gave Skirk stronger normal attacks and more C1 blades. The
  second fight does not show it.

The second one (same boss and team, 44 s, no burst at the end) is the reference:
Skirk lands 66 hits in game and 65 in gcsim, and her C1 blades deal 1.21M against
1.19M. It also showed that a step landing twice, cut in half by a burst or a dash,
was exported as a second string. Fixed (`lands_late`).

Four more fights, on 2026-12-28, in the Miliastra Wonderland's DPS test. "Before" and
"after" are the export without and with the fixes below:

| Team | Game | gcsim before | gcsim after |
|---|---|---|---|
| Mavuika, Nicole, Xilonen, Citlali | 6.38M | 6.46M | 6.47M (+1%) |
| the same, with a charged attack held | 5.94M | 5.12M | 6.07M (+2%) |
| Flins, Ineffa, Columbina, Yelan | 9.47M | 8.21M | 9.16M (-3%) |
| Yelan, Fischl, Kuki, Xingqiu | 2.80M | 2.37M | 2.47M (-12%) |

- Mavuika spins on her bike as long as the attack is held. It was exported as one
  charged attack; now as one per turn, counted from her hits (`spins`);
- a skill used in the stance opened by another, as Flins does, was skipped because of
  the cooldown of the first. The config now also asks gcsim if it is `ready`;
- Xingqiu's rain swords were taken for his own normal attacks, in the rotation and in
  the split of his damage. Fixed in `tools/build_steps.py` and `tools/build_origins.py`;
- the gap left on the last team is mostly Yelan's burst: about 92 hits in gcsim, 115 in
  game. Likely cause, not proven: attacks that hit nothing are not exported, and they
  trigger her burst too;
- gcsim (f9fe5f2) does not know Nefer either.

If a gap comes back, compare hits, crits and best hit per character with
`source_damage_instances` in the gcsim result: fewer hits, or weaker ones?
