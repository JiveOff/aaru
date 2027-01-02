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
| `timer` | no | The game's own timer, if it timed the fight. See below |
| `records` | no | Event types that the writer looked for, among those added later: see below |
| `team` | yes | The player's characters, in team order |
| `enemies` | yes | Enemies hit or attacking during the fight |
| `build` | no | The team's gear, see below |
| `events` | yes | What happened, sorted by `t` |

`mode` has a `type`:

- `abyss`, with `floor` and `chamber`;
- `theater`;
- `stygian`, with optional `difficulty` (1 to 6) and `battle` (1 to 3);
- `wonderland`, the Miliastra Wonderland.

`timer` is for the DPS tests of the Miliastra Wonderland, whose timer does not run from
the first to the last hit. `start` and `last_hit`, the last hit the game counted, are in
milliseconds like the `t` of an event, and `duration` is the time the game shows, in
milliseconds. It is missing if the timer was not seen to stop.

`records` tells a fight without such an event from a file whose writer did not know them.
Only `cooldown` is listed today: a file where it is missing says nothing about the cooldowns.

`team` entries have a `ref`, the character's `id`, and optionally `key`, its name
in the GOOD format, and `special_energy`, for a character whose burst does not use energy:
its `name`, `fighting_spirit` (Mavuika) or `serpents_subtlety` (Skirk), and `burst`, the
amount the burst needs. `enemies` entries have a `ref`, the monster's `id`, and
optionally `level`, `max_hp` (the most it had while it was hit) and `resistances`. Two enemies of the same kind are two
entries. `resistances` gives, for `physical` and each element, the enemy's own
resistance: 0.1 is 10%. It leaves out what the team's effects take away, and what the
enemy's own phases add (armour): both are `buff` events.

`ref` is a short name used by the events. It is only valid inside the file.

## Build

`build` is a [GOOD](https://frzyc.github.io/genshin-optimizer/) object, version 2,
limited to the team's characters and what they wear when the fight starts. It is
linked to `team` by `key`. Both Travelers are `Traveler`. As in GOOD, talent
levels do not include the constellation bonus.

## Events

Every event has a `type` and `t`, in milliseconds from the first hit dealt to
an enemy. `t` is negative for what came just before. Aaru leaves out the time during which
the game was paused, when it is sure of it.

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
| `reaction` | no | The reaction that raised this damage: `vaporize`, `melt`, `aggravate` or `spread` |
| `counts_as` | no | The reaction that this damage belongs to, one of those of [`reaction`](#reaction-an-elemental-reaction-was-triggered): dealt by the reaction itself, such as `swirl`, or by an attack that counts as it, such as Nefer's shadows for `lunar_bloom`. Missing if it is ordinary damage, or not identified |
| `on_cryo` | no | `true` if the enemy already had Cryo on it, or was Frozen, before this hit |
| `action` | no | For an attack of the player's characters: `normal`, `charged` or `plunge`. The attacks of a skill's stance have it too: `normal` can come with `origin` `skill` or `other`. Missing if it is something else, or not identified |
| `step` | no | Which hit of the string, from 1, for `normal` |
| `impact` | no | Where it landed, as `at` of `position` |

A hit whose `from` and `to` are the same enemy is damage it does to itself, such as
a broken shield. It is not the team's damage.

The hash starts at 0; for each byte of the name, it becomes `hash * 131 + byte`,
modulo 2^32.

### `absorbed`: damage taken by an enemy's shield

The same fields as `hit`, where `damage` is what the shield took. The enemy lost
nothing by it: do not add it to the damage or the DPS. A hit that also took HP has a
`hit` event beside this one. A file without any may come from a writer that does not
record them.

### `blocked`: damage that a shield of the team stopped

The same fields as `hit`, where `to` is a character and `damage` is what the shield stopped.
A hit that broke the shield can have a `hit` event beside this one, for the rest. Hits stopped
before the first one on an enemy are left out. A file without any may come from a writer that
does not record them.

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

### `application`: an element was applied without a reaction

`from`, as for a reaction, `to`, the `ref` of the enemy, and `element`. A file without any
may come from a writer that does not record them.

### `aura`: what is left of an element on an enemy

| Field | Required | Content |
|---|---|---|
| `of` | yes | `ref` of the enemy |
| `aura` | yes | `pyro`, `hydro`, `cryo`, `electro`, `dendro`, `quicken`, `frozen`, `burning` or `burning_fuel` (the Dendro that a burning enemy uses up) |
| `left` | yes | The amount from now on, in units (U). An attack of 1U leaves 0.8 on an enemy without any element. 0 when it is gone |
| `rate` | no | How many units go away each second from now on. Missing when it is gone |

One event for each aura there at the first hit, then one for each change that time alone does
not explain: the element was put again, a reaction used some, or hits slowed it down. In
between, the amount at `t2` is `left - rate * (t2 - t) / 1000`, and the aura is over once that
reaches 0, without another event. Several auras can be there at once, as for Electro-Charged:
each has its own events. `burning` stays at 2 for as long as the enemy burns.

These amounts are those of the player's game, not of the server, and come just after the hit
of the same moment. A file without any may come from a writer that does not record them, and
an aura from before the writer saw the enemy can be missing.

### `hp`, `energy`, `special_energy`, `bond`: how much is left

| Field | Required | Content |
|---|---|---|
| `of` | yes | `ref` of the character, or of the enemy for `hp` |
| `value` | yes | The amount from now on |
| `max` | no | Its maximum at that moment |
| `change` | no | What was gained, or lost if negative. Missing if the game does not say |
| `cause` | no | Why, see below |
| `element` | no | For a particle or an orb: an element of `hit`, or `clear` for those without one |
| `from` | no | For a particle or an orb: `ref` of the character who made it, or of the enemy that dropped it. Missing if it is not known |

One event with the amount at the start of the fight, or at the first hit on an enemy, then
one for each change. An enemy at 0 is dead. These are the server's amounts: they come a
few hundredths of a second after what caused them, such as a hit.

`energy` is what the burst costs, and its `max` that cost. `special_energy` is what some
characters have instead: see `team`. Their burst needs less than the maximum and takes
everything, so an `energy` event is never written for them.

`bond` is the Bond of Life of a character, in HP points, not rounded and without `max`. An
attack that takes a part of it is worked out from the amount before. Its `bond` event comes
after the `hit`, also with the same `t`, but now and then up to 16 ms before it. A file
without any may come from a writer that does not record it.

| `cause` | Of | Meaning |
|---|---|---|
| `particle`, `orb` | energy | Picked up. An orb is worth three particles |
| `talent` | energy | Given by a talent, without a particle |
| `burst` | energy | Spent |
| `healing` | hp | Given by an effect or by food |
| `drain` | hp | Taken by an effect of the team, such as Furina's |
| `fall` | hp | Lost by falling |
| `statue` | hp | Given by a Statue of The Seven |
| `talent` | bond | Added by an ability |
| `drain` | bond | Taken by an ability, such as Arlecchino's attacks |
| `paid` | bond | The last of it was paid, and nothing is left |

Every particle gives one `energy` event per character, on the field or not. `change` is
what the character really received, recharge included: 0 at full energy, and less than the
particle was worth when it filled the gauge. That is how to find energy that was wasted.

HP that changes without a `change` comes with a new maximum, or from a cause that the game
did not tell. The damage of a hit is in its `hit`.

### `heal`: a character was healed

| Field | Required | Content |
|---|---|---|
| `from` | yes | `ref` of the character who heals, also through something they placed, `"ally"`, or `null` if it is nobody's or if the game does not say |
| `to` | yes | `ref` of the character |
| `amount` | yes | HP given, whether or not there was room for them |
| `gained` | yes | HP really gained, 0 at full HP |
| `food` | no | `true` for food |
| `ability`, `ability_hash` | no | The effect that heals, as in `hit`. Missing when the game does not say, or when several could be it |

The same HP are also in an `hp` event with `healing` as its `cause`, at about the same `t`: do
not add both. `amount` minus `gained` is what was lost, or what the character makes something
else of, such as Arlecchino. A file without any may come from a writer that does not record
them.

### `shield`: a shield was put on the team

| Field | Required | Content |
|---|---|---|
| `from` | yes | `ref` of the character whose shield it is, `"ally"`, or `null` if the game does not say |
| `to` | no | `ref` of the only character it protects. Missing if it is whoever is on the field |
| `until` | no | When it ended, broken or not, counted like `t`. Missing if it did not before the end of the fight |
| `ability`, `ability_hash` | no | The effect that puts it, as in `hit` |

One event each time it is put, also when it replaces itself. The shields already there at the
first hit have a negative `t`. Several can be there at once. The game does not tell how much a
shield can take: what it stopped is in the `blocked` events. A file without any may come from a
writer that does not record them.

### `particle`: energy to pick up appeared

| Field | Required | Content |
|---|---|---|
| `from` | yes | `ref` of the character who made it, also through something they placed, or of the enemy that dropped it, `"ally"`, or `null` if the game does not say |
| `element` | yes | An element of `hit`, or `clear` |
| `orb` | no | `true` for an orb, worth three particles |
| `until` | no | When it was picked up, counted like `t`. Missing if it was not, or not before the end of the fight |
| `ability`, `ability_hash` | no | The effect that made it, as in `hit`: a talent, or a weapon such as those of the Favonius series |

One event for each particle or orb. What it gave is in the `energy` events, which have the same
`from`. A file without any may come from a writer that does not record them.

### `buff`: an effect changed stats

| Field | Required | Content |
|---|---|---|
| `until` | no | When it was taken off, or the last of its `hits` landed, counted like `t`. Missing if the fight ended first |
| `from` | yes | `ref` of the character whose effect it is, `"ally"`, or `null` if the game does not say, as for some reactions |
| `to` | yes | `ref` of the character or the enemy it is on |
| `origin` | no | `attack`, `skill`, `burst`, `passive`, `constellation`, `weapon`, `set`, `resonance`, `reaction`, `moonsign`, `ley_line`, `benediction` |
| `origin_id` | no | Number of the constellation, or the game's ID of the weapon, set or benediction of the Spiral Abyss |
| `ability` | no | The game's internal name for the effect |
| `ability_hash` | no | The hash of that name, when the name is not known |
| `on_field` | no | `true` if it only counts while its holder is on the field, `false` if only while off it |
| `hits` | no | How many hits it is for |
| `stacks` | no | How many stacks give these amounts, for Stellar-Conduct's field: 0 to 12 |
| `on_cryo` | no | `true` if it only counts for hits with `on_cryo` |
| `only` | no | For some hits only: `against` if the enemy must be under another effect of the same character, `some_attacks` if only a part of the character's attacks get it, `boosted` if a reaction must raise the hit, `enemy` if it depends on the enemy's HP or on what is on it |
| `stats` | yes | What changes: a list of `stat`, and `value` if the amount is known. With `attacks` or `elements`, only for these hits, and with `reactions`, only for the damage of these reactions |

`t` can be long before the fight. Percentages are ratios: `-0.2` is 20% less. The
stats are `atk`, `hp`, `def` and `em` in points, and as ratios `atk%`, `hp%`, `def%`,
`ignored_def`, `crit_rate`, `crit_damage`, `recharge`, `healing`, `healing_received`,
`attack_speed`, `damage`, `flat_damage` in points, `resist`, `<element>_damage`, `<element>_resist`,
`<reaction>_reaction`, `<reaction>_multiplier` (what its whole damage is multiplied by: 1.5 is
50% more) and `<reaction>_elevation` (what the game calls "Elevated": 0.05 is 5% more on its whole
damage), with the elements of `hit` and the reactions of `reaction`.

`attacks` is a list of `normal`, `charged`, `plunge`, `skill` and `burst`, and `elements`
of the elements of `hit`, or `physical`. `reactions` is a list of the reactions of `reaction`: no
field of a `hit` tells their damage from the rest. Characters can share the `hits` of one buff: it
is then one event per character, with the same `ability`.

Without a `value`, the amount is not known, and sometimes the game does not tell either whether the
bonus counts at that time.

An amount that changes during an effect, as with Furina's burst, gives one event per
amount.

To find what was behind a hit, take the buffs on its `from` and `to` at that time. The
game sometimes uses the stats of the moment when the attack was made instead.

### `press`: the player used an action

`by` (a `ref`), `action` (`attack`, `skill` or `burst`), and optionally `skill`,
the game's skill ID. The ID matters: Skirk has two bursts, 11145 and 11147. `held` is
`true` for a skill known to be held, and missing if it was tapped or if the writer cannot
tell.

**A press is not a success.** The game also reports presses made without energy or
during a cooldown. Whether something came out is for the reader to work out from
the hits.

### `cooldown`: a cooldown started, or changed other than with time

| Field | Required | Content |
|---|---|---|
| `of` | yes | `ref` of the character |
| `action` | yes | `skill` or `burst` |
| `skill` | no | The game's skill ID, when it is for this one only |
| `start` | no | `true` if the skill was really used, unlike a `press`: its whole cooldown starts, or one of its charges is used |
| `reset` | no | `true` if nothing is left of it. With several charges, at least one is given back |
| `seconds` | no | What is added to it, negative when it gets shorter |
| `share` | no | The same as a part of the whole cooldown: `-0.5` takes half of it away |
| `ability`, `ability_hash` | no | The effect behind it, as in `hit`: a weapon of the Sacrificial series, a talent |

It is told when the effect comes, whether or not the player uses the skill again. Without
`start`, `reset`, `seconds` nor `share`, the amount is not known. It may come when nothing was
left of the cooldown.

A `start` is only there when the game's reports leave no doubt: many skills never have one, and
two skills that share a cooldown, such as Furina's, both start at once.

Aaru does not tell what these do to a cooldown, because the game's data describes it in another
way: Arlecchino's burst, Cyno's skill, Danica's second constellation, the Electro Traveler's
skill, Eula's burst, Gaming's skill, Itto's second constellation, Ningguang's second
constellation, Qiqi's passive, Razor's burst, Varka's skill and first passive, Venti's burst and
Hexerei bonus, and Xianyun's skill. Neither does it tell a share taken off every cooldown, such
as the Anemo resonance's, nor what the events and the game modes change.

### `move`: something the character did

`by`, and `action`: `normal`, `charged`, `plunge`, `dash` or `jump`. For `normal`,
`step` is the hit's place in the string, from 1.

Attacks may be deduced from their hits: one that touches nothing can be missing.

### `swap`: a character comes onto the field

`to`, the `ref` of the character. The first one, at `t` 0 or before, tells who started the
fight.

### `distance`: distance to the nearest enemy

`by`, and `meters`, height ignored. It holds until the next `distance` event.

### `position`: where someone was

`of`, the `ref` of a character or of an enemy, and `at`, three numbers in metres in the
game's world: the height is the second one. Two places are only worth comparing within a file.

The game does not tell them at each hit: about twice a second for the character who is played,
and for an enemy when it moves, sometimes seconds apart. Each event is what was told, at the time
when it was told, and writers do not guess the rest:

- to place someone at a hit, take the events before and after it, and go from one to the other
  in a straight line. The first event of someone can be long before the fight: they had not
  moved since. One event of each can follow the last hit, for that reason;
- the result is often within 30 cm, but metres away during a dash or a jump of the enemy. A rule
  such as "within 8 m" is not settled near its limit;
- `impact` is exact, at the time of the hit, but it is on the enemy's body, and not at its
  centre;
- a character off the field has no position: the game counts from the one who is played.

A file without any may come from a writer that does not record them.

### `motion`: how a character moves

`by`, and `state`: `still`, `walk`, `run`, `sprint`, `dash`, `jump`, `busy` or `other`. It
holds until the next `motion` event, whoever it is about.

`run` is what the movement keys give, and `walk` the slow pace. `dash` is only the start of
one: another state follows. `busy` is any animation, such as an attack or a skill, and
`other` anything else, such as a fall. The states are the game's: a movement key held during
an attack does not show until the attack lets the character go.

This is what tells a walk cancel (`W`) from a string played without one: `run` between two
`busy`, for a moment. After a `dash`, it is a dash walk (`DW`). Aaru takes up to 0.6 s for
such a moment. The game does not say whether it was meant. A file without any `motion` may
come from a writer that does not record them: nothing can be said of its walk cancels.

### `fps`, `ping`: the player's game and connection

`value`: frames per second, or milliseconds to the server and back. It holds until the next
event of the same type. Both are what the game tells, `fps` every 5 s and `ping` every second,
so a short drop can be missed. A file without any may come from a writer that does not record
them, or from a fight with other players for `ping`.

Some effects depend on them: with a high ping, Echoes of an Offering triggers less reliably.

## Computing DPS

Two tools should find the same number. Add up the `damage` of hits whose `to` is an
enemy, except those where `from` equals `to`, and divide by the time between the
first and the last of these hits, at least one second. `"ally"` and `null` hits
count in the fight's total, not in any character's.

With a `timer`, the game's own figure is the damage up to `last_hit` divided by `duration`.
A tool that shows it says so.

## Checking a file

[`crates/fight-engine`](../crates/fight-engine) checks that a file holds together: the HP an
enemy lost against the hits, the energy, who was on the field, gear that can exist. With the
game's data and a `build`, it also works out the damage of some characters' hits. It cannot
tell that a fight took place: nothing in the game signs one.

## Privacy

A file is made to be shared. Writers:

- never include a UID, a nickname, an item GUID or a session's entity IDs;
- write other players only as `"ally"`, and leave out the hits they take;
- let the user leave out `build`. Exact artifact substats could be matched with a
  public profile, which identifies the player even without a UID;
- only export when the user asks.

## License

This document and its example are under the [MIT license](LICENSE-MIT), so that any tool can
use this format. The rest of Aaru is under the GPL.
