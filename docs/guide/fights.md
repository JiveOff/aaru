# Fights

[All pages](README.md)

<p align="center">
  <img src="../images/fight.png" alt="A fight in Aaru: DPS over time, who is on the field, the energy of each character and the buffs, all on the same timeline" width="830">
</p>

Co-op has not been tested yet: fights with other players may be wrong or incomplete.

## Damage

- **Test your builds** wherever you like. The DPS test worlds that players make in Miliastra
  Wonderland are great for it, some with an enemy that never dies: Aaru goes well with
  them, and shows what is behind the total. In Teyvat, hit the nearest enemy to compare two
  artifacts.
- **Live DPS**, for the team and each character: damage, share, crit rate, best hit.
  It runs from the first hit to the last.
- **Shields**: the damage absorbed by enemies' shields, and a switch to count it in the DPS
  or not. The same goes for hits on an enemy whose HP are locked, between two phases.
- **Healing**: who heals, how much HP it gave back, and how much was not received.
- **Where the damage comes from**: each attack, skill, burst, passive and reaction.
- **FPS and ping** of your game, on average, beside the time of the fight. The ping is only
  known when you play alone. Some effects depend on it, such as Echoes of an Offering.
- **Reactions** triggered by each character, and the **resistances** of enemies.

## The timeline

- **A timeline of the fight** under the DPS chart: who is on the field and what they play,
  the energy of each character, when their burst was ready, their HP, and the particles
  wasted on a full gauge. The **reactions** of each character are marked there, and so is
  what you prepared just before the first hit. Zoom in with Ctrl and the mouse wheel,
  or switch from the DPS to **each hit**, one by one.
- **Burst cooldowns**, under the energy of each character: gray while the burst cools down, yellow while
  it waits, faint if the energy is missing. Beside each Q, how long after its cooldown it was used.
  For Mavuika and Skirk, whose burst is stronger with a fuller gauge, only the time spent full counts.
- **Skill cooldowns**, folded at the bottom of the timeline: when each skill was ready again, and each
  reset of a Sacrificial weapon, used or not. Lasting reductions, such as the Anemo resonance, are not counted.
- **Buffs and debuffs** on the same timeline: who buffs whom, when and by how much. Click a
  hit to see what was active when it landed, on your character and on the enemy.
  Above them, **the stats of your character at that moment**, buffs included: HP, ATK, DEF,
  Elemental Mastery, CRIT, Energy Recharge and damage bonus, with what the fight added in green.
  Point at a buff of the timeline for all that it gives, and where it comes from.
- **Elements on the enemy**: how much of each element is left on it, what each hit used up, and
  for how long it stays. Only for fights recorded since 0.1.7.
- **Your rotation**, written as it was played, for example
  `Furina E > Skirk E N2Q N5D N5C N5D N5`. It can show walk cancels too, such as `N3W`: this
  is a first try, and can miss some.

<p align="center">
  <img src="../images/hits.png" alt="The details of a hit in Aaru: 870,774 from Odette, with each buff behind it and who gave it" width="830">
</p>

## Past fights

- **Endgame modes** are recognized: Spiral Abyss, Imaginarium Theater, Stygian Onslaught
  and Miliastra Wonderland. In some DPS test worlds, Aaru can follow the world's own timer.
- **History**: find any past fight by enemy, character or mode, and pin the ones that matter.
  Choose which ones are listed, by length, place and enemy: the others are hidden, never
  erased. Full details are kept for 90 days by default, or forever if you prefer.
- **Export** to [gcsim](https://gcsim.app), to compare a fight with its simulation, or to
  an [open file format](../fight-format.md). The file holds only the day of the fight, but
  its name also gives the time: rename it if you would rather not share that.
