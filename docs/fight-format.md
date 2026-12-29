# genshin-fight: an open format for recorded fights

One JSON file (UTF-8, `.fight.json`) describes one Genshin Impact fight, so that
any tool can analyze it. Nothing in it is specific to Aaru.
[fight-format.example.json](fight-format.example.json) is a complete file, with
made-up values.

## Rules for readers and writers

- A missing optional field means "unknown", never zero or false. Writers leave out
  what they did not observe instead of guessing.
- Readers ignore the fields and event types they do not know.
- `version` only goes up when an existing field is removed or changes meaning.
  Adding a field, an event type or a value to a list does not change it. Readers
  refuse a version higher than the ones they know.
- IDs are the game's public ones (character, monster, skill), the same for
  everyone. IDs specific to a session or an account are not allowed.

## Top level

| Field | Required | Content |
|---|---|---|
| `format` | yes | Always `"genshin-fight"` |
| `version` | yes | `1` |
| `source` | yes | `app`, and optionally `app_version`: what wrote the file |
| `game_version` | no | For example `"7.3"` |
| `date` | no | Player's local day, `YYYY-MM-DD`. No time of day |
| `mode` | no | See below. Missing outside the endgame modes, or if unknown |
| `team` | yes | The player's characters, in team order |
| `enemies` | yes | Enemies hit or attacking during the fight |
| `build` | no | The team's gear, see below |
| `events` | yes | What happened, sorted by `t` |

`mode` has a `type`:

- `abyss`, with `floor` and `chamber`;
- `theater`;
- `stygian`, with optional `difficulty` (1 to 6) and `battle` (1 to 3);
- `wonderland`, the Miliastra Wonderland.

`team` entries have a `ref`, the character's `id`, and optionally `key`, its name
in the GOOD format. `enemies` entries have a `ref`, the monster's `id`, and
optionally `level`, `max_hp` and `resistances`. Two enemies of the same kind are two
entries. `resistances` gives, for `physical` and each element, the enemy's own
resistance: 0.1 is 10%. It leaves out what the team's effects take away.

`ref` is a short name used by the events. It is only valid inside the file.

## Build

`build` is a [GOOD](https://frzyc.github.io/genshin-optimizer/) object, version 2,
limited to the team's characters and what they wear when the fight starts. It is
linked to `team` by `key`. Both Travelers are `Traveler`. As in GOOD, talent
levels do not include the constellation bonus.

## Events

Every event has a `type` and `t`, in milliseconds from the first hit dealt to
an enemy. `t` is negative for what came just before.

### `hit`: damage dealt or taken

| Field | Required | Content |
|---|---|---|
| `from` | yes | `ref` of the attacker, `"ally"` for another player's character, or `null` if the game does not say, as for some reactions |
| `to` | yes | `ref` of the target |
| `damage` | yes | Damage shown by the game, greater than 0 |
| `crit` | no | Boolean |
| `element` | no | `physical`, `pyro`, `hydro`, `dendro`, `electro`, `cryo`, `anemo`, `geo` |
| `origin` | no | `attack`, `skill`, `burst`, `passive` (constellations included), `other` (not identified) |
| `summon` | no | `true` if dealt by something the attacker placed or shot |
| `ability` | no | The game's internal name for the effect |
| `ability_hash` | no | The hash of that name, when the name is not known |
| `gadget` | no | The game's type ID of the summon or projectile that hit |

A hit whose `from` and `to` are the same enemy is damage it does to itself, such as
a broken shield. It is not the team's damage.

The hash starts at 0; for each byte of the name, it becomes `hash * 131 + byte`,
modulo 2^32.

### `absorbed`: damage taken by an enemy's shield

The same fields as `hit`, where `damage` is what the shield took. The enemy lost
nothing by it: do not add it to the damage or the DPS. A hit that also took HP has a
`hit` event beside this one. A file without any may come from a writer that does not
record them.

### `reaction`: an elemental reaction was triggered

| Field | Required | Content |
|---|---|---|
| `from` | yes | `ref` of the character who triggered it, `"ally"`, or `null` if the game does not say |
| `to` | no | `ref` of the enemy. Missing for a reaction on something else, such as a Dendro core |
| `reaction` | no | See below. Missing if the reaction has no known name |
| `reaction_id` | no | The game's number for it, when the name is not known |

`reaction` is one of `overloaded`, `vaporize`, `burning`, `bloom`, `melt`, `frozen`,
`electro_charged`, `superconduct`, `swirl`, `crystallize`, `shatter`, `quicken`,
`aggravate`, `spread`, `burgeon`, `hyperbloom`, `lunar_charged`, `lunar_bloom`,
`lunar_crystallize`, `stellar_conduct`, `stellar_swirl`.

One event for each time it is triggered, not for the damage that follows, which is
in the hits. A file without any may come from a writer that does not record them.
Reactions triggered by other players may be missing.

### `buff`: an effect changed stats

| Field | Required | Content |
|---|---|---|
| `until` | no | When it was taken off, or the last of its `hits` landed, counted like `t`. Missing if the fight ended first |
| `from` | yes | `ref` of the character whose effect it is, `"ally"`, or `null` if the game does not say, as for some reactions |
| `to` | yes | `ref` of the character or the enemy it is on |
| `origin` | no | `attack`, `skill`, `burst`, `passive`, `constellation`, `weapon`, `set`, `resonance`, `reaction`, `moonsign` |
| `origin_id` | no | Number of the constellation, or the game's ID of the weapon or set |
| `ability` | no | The game's internal name for the effect |
| `ability_hash` | no | The hash of that name, when the name is not known |
| `on_field` | no | `true` if it only counts while its holder is on the field, `false` if only while off it |
| `hits` | no | How many hits it is for |
| `stats` | yes | What changes: a list of `stat`, and `value` if the amount is known. With `attacks` or `elements`, only for these hits |

`t` can be long before the fight. Percentages are ratios: `-0.2` is 20% less. The
stats are `atk`, `hp`, `def` and `em` in points, and as ratios `atk%`, `hp%`, `def%`,
`ignored_def`, `crit_rate`, `crit_damage`, `recharge`, `healing`, `healing_received`,
`attack_speed`, `damage`, `flat_damage` in points, `resist`, `<element>_damage`, `<element>_resist` and
`<reaction>_reaction`, with the elements of `hit` and the reactions of `reaction`.

`attacks` is a list of `normal`, `charged`, `plunge`, `skill` and `burst`, and `elements`
of the elements of `hit`, or `physical`. Characters can share the `hits` of one buff: it
is then one event per character, with the same `ability`.

An amount that changes during an effect, as with Furina's burst, gives one event per
amount.

To find what was behind a hit, take the buffs on its `from` and `to` at that time. The
game sometimes uses the stats of the moment when the attack was made instead.

### `press`: the player used an action

`by` (a `ref`), `action` (`attack`, `skill` or `burst`), and optionally `skill`,
the game's skill ID. The ID matters: Skirk has two bursts, 11145 and 11147.

**A press is not a success.** The game also reports presses made without energy or
during a cooldown. Whether something came out is for the reader to work out from
the hits.

### `move`: something the character did

`by`, and `action`: `normal`, `charged`, `plunge`, `dash` or `jump`. For `normal`,
`step` is the hit's place in the string, from 1.

Attacks may be deduced from their hits: one that touches nothing can be missing.

### `distance`: distance to the nearest enemy

`by`, and `meters`, height ignored. It holds until the next `distance` event.

## Computing DPS

Two tools should find the same number. Add up the `damage` of hits whose `to` is an
enemy, except those where `from` equals `to`, and divide by the time between the
first and the last of these hits, at least one second. `"ally"` and `null` hits
count in the fight's total, not in any character's.

## Privacy

A file is made to be shared. Writers:

- never include a UID, a nickname, an item GUID or a session's entity IDs;
- write other players only as `"ally"`, and leave out the hits they take;
- let the user leave out `build`. Exact artifact substats could be matched with a
  public profile, which identifies the player even without a UID;
- only export when the user asks.

## Not covered yet

Held or tapped skills, energy, character swaps, healing, and enemy HP over
time. These can be added without changing `version`.

## License

This document and its example are under the [MIT license](LICENSE-MIT), so that any tool can
use this format. The rest of Aaru is under the GPL.
