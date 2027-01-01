# WebSocket for other tools

Aaru can tell other programs on the same computer what happens in the game: an
overlay in OBS, a web page, a script. It is on by default since 0.1.7, and only
answers those who have a key: [ask the player for one](http.md#asking-for-access), or copy the
address under Settings, Tools. That page turns it off, shows the events going through, live, and an
example to copy in JavaScript or in Python.

To ask for something once, such as a past fight, the same port also answers over HTTP: see
[http.md](http.md).

To show Aaru's own overlay in OBS, no tool is needed: see Settings, Overlay and streaming.

```
ws://127.0.0.1:22780/?key=<key>
```

## Choosing the events

A tool chooses what it receives in the address, with commas:

```
ws://127.0.0.1:22780/?key=<key>&events=hit,reaction
```

| Event | When |
|---|---|
| [`state`](#state) | The place, the team or the character on the field changes |
| [`fight`](#fight) | The current fight goes on |
| [`fight_end`](#fight_end) | A fight is over |
| [`hit`](#events-of-the-fight) | An enemy is hit |
| [`action`](#events-of-the-fight) | The player attacks, uses a skill, dashes |
| [`reaction`](#events-of-the-fight) | A reaction is triggered on an enemy |
| [`application`](#events-of-the-fight) | An element is applied to an enemy, without a reaction |
| [`buff`](#buffs) | An effect that changes stats is put on a character or an enemy, or ends |
| [`exploration`](#events-of-the-game) | An area's progress goes up |
| [`wish`](#events-of-the-game) | A wish is made |
| [`achievement`](#events-of-the-game) | An achievement is completed |
| [`item`](#events-of-the-game) | Materials or currencies are gained |
| [`character`](#events-of-the-game) | A character is obtained or raised |
| [`gear`](#gear) | A character's weapon or artifacts change, or go up |

Without `events`, a tool gets `state`, `fight` and `fight_end`. A name that Aaru does
not know is ignored: `events`, in `hello`, says what the connection really gets.

[websocket-example.html](websocket-example.html) is a complete tool in one page:
open it with `#` and the address at the end, and it shows the current DPS.

## Rules

- Tools only listen. Whatever they send is ignored, and nothing reaches the game.
- Only programs on this computer can connect. Any web page open in a browser may
  try to, which is why the key is required: without it, the answer is HTTP 401.
  Aaru never shows the key in its window, only copies it. One key opens everything.
- A tool can also [ask for a key of its own](http.md#asking-for-access): the player accepts it
  in Aaru, and can take it back without changing the others.
- The user can do without the key, at the bottom of the same page. Programs then
  connect without it, and so do the pages of a local server (`http://localhost`).
  Other pages still need it, even one opened as a file: a browser does not tell it
  apart from a web site.
- Every message is a JSON object in one text frame, with a `type`, unless the tool
  asks for [protobuf](#protobuf). Ignore the
  types and fields you do not know: new ones may come. `api`, in `hello`, goes up
  when something existing is removed or changes meaning.
- `null` means unknown, or that there is none.
- On connecting, a tool gets `hello`, then the last `state`, `fight` and `fight_end`,
  in any order. After that, it gets a message when something changes, looked for about
  five times a second. The other events only tell what happens from then on.
- The connection closes when Aaru does, when the key or a setting changes, when the player takes
  the access back, or when a
  tool falls too far behind. Connect again after a second or two.

Characters are `{ "id", "key", "name" }`: the game's ID, the name in the
[GOOD](https://frzyc.github.io/genshin-optimizer/) format, which never changes, and
the name in Aaru's language.

Chrome, Edge and Firefox ask the user's permission before a public website reaches a program on
the computer. Connect after a click, and tell the user what the question is about. Safari does
not let such a site connect at all.

## Protobuf

JSON is the simplest, and small enough: about 1 KB per message. For typed code
generated in your language, or smaller messages, the same ones also exist in
[Protocol Buffers](https://protobuf.dev), described by [aaru.proto](aaru.proto).

A tool chooses with the WebSocket subprotocol it asks for when it connects, at the
same address:

| Subprotocol | Messages |
|---|---|
| none, or `aaru.json` | JSON, in text frames |
| `aaru.protobuf` | `aaru.Message`, in binary frames |

In JavaScript, with [protobuf.js](https://github.com/protobufjs/protobuf.js):

```js
const root = await protobuf.load("aaru.proto");
const Message = root.lookupType("aaru.Message");
const socket = new WebSocket(address, "aaru.protobuf");
socket.binaryType = "arraybuffer";
socket.onmessage = ({ data }) => {
  const { fight } = Message.decode(new Uint8Array(data));
  if (fight) {
    console.log(fight.dps);
  }
};
```

Names and values are those described below. Two differences: the type is the field of
`Message` that is set, and an unknown value is absent instead of `null`.

## `hello`

`app`, `app_version`, `api` (now 1), `game_version`, `events`: the types this
connection gets, and `packets`: whether it gets the game's packets.

## `state`

| Field | Content |
|---|---|
| `status` | `starting`, `waiting` (game closed), `opened`, `connecting`, `playing`, `login_missed` (the game was already logged in: restart it), `key_lost` (unreadable session), `incomplete` (a part of the game's data was missed, log in again), `replay`, `failed` |
| `since` | Start of the play session, in Unix seconds |
| `place` | `name` and `area`, in Aaru's language |
| `mode` | Endgame mode, as in [fight-format.md](fight-format.md) |
| `team` | The characters, in order |
| `on_field` | The character being played |

## `fight`

The current fight, or the last one. Sent again as it goes on.

| Field | Content |
|---|---|
| `started` | First hit on an enemy, in Unix milliseconds. Identifies the fight |
| `over` | Boolean. A fight can resume after it seemed over |
| `mode` | As in `state`, when the fight started |
| `seconds`, `damage`, `dps` | For everyone, unattributed damage included. `seconds` goes from the first to the last hit, without the pauses |
| `timer` | In a DPS test of the Miliastra Wonderland, `seconds`, `damage` and `dps` on the game's own timer: what the game shows, and Aaru's window by default. `null` elsewhere |
| `absorbed` | What the enemies' shields took, not in `damage` nor `dps`, whatever Aaru's own window shows |
| `characters` | Highest damage first. Each has also `damage`, `dps`, `hits`, `crits`, `best`, `absorbed`, and `ally`: `true` for another player's character |
| `enemies` | `number`, as in the events of the fight, `id`, `name`, `level`, `hp`, `max_hp` (the most it had while it was hit), and `resistances` as in [genshin-fight](fight-format.md) |

## `fight_end`

`started`, and `log`: the whole fight, hit by hit, in the
[genshin-fight](fight-format.md) format, without the gear. If the fight resumes, a
new `fight_end` with the same `started` replaces the previous one.

## Events of the fight

`hit`, `action`, `reaction`, `application` and `buff` are sent one by one. They start with a
hit on an enemy: the actions just before it come at the same time. All of them have:

| Field | Content |
|---|---|
| `fight` | `started` of the fight |
| `id` | Tells the event apart from the others of this fight |
| `t` | Milliseconds since the first hit, negative before it. Pauses of the game count here, unlike in `seconds` |
| `cancelled` | `true` if it did not happen after all |

**An event may be sent again with the same `id`: it replaces the previous one.** The
server sometimes corrects the damage of a hit, or refuses it (`cancelled`), and a held
skill is only recognized a moment after the press. A tool that adds up damage should
keep it by `id`. For a DPS, `fight` is simpler.

`from` is a character with `ally` (`true` for another player's), or `null` if the
game does not say. `to` is an enemy, or `null` for something else such as a Dendro
core: `number` (from 1, to tell two of the same kind apart in this fight), `id` and
`name`. `number` is not the `ref` of `fight_end`.

| Event | Fields |
|---|---|
| `hit` | `from`, `to`, `damage` (what the enemy lost), `absorbed` (what its shield took, in a `hit` of its own), `crit`, `element`, `origin`, `summon`, `on_cryo` (the enemy already had Cryo on it, or was Frozen), `action` and `step` (which attack, see below), and `buffs`: the `id` of each [buff](#buffs) on the attacker or on the enemy at that moment |
| `action` | `by` (a character), `action`, `step`, `skill`, and `held`: `true` once a held skill is recognized, which Aaru only can for some characters |
| `reaction` | `from`, `to`, `reaction`, and `reaction_id` when it has no known name |
| `application` | `from`, `to`, `element` |

Values are those of [genshin-fight](fight-format.md). In `action`, `attack`, `skill` and
`burst` are presses, successful or not; `normal` (with its `step`), `charged`, `plunge`,
`dash` and `jump` are what the character did. In `hit`, `action` is `normal`, `charged` or
`plunge`, and `null` when it is something else, when Aaru cannot tell, or for another
player's character. It does not follow from `origin`, which says what the damage comes from:
a normal attack made during a skill's stance, such as Clorinde's or Anastasya's, can have
`action` `normal` and `origin` `skill`. To count normal attacks, read `action`. Hits taken by the team are only in
`fight_end`.

### Buffs

`buff` is sent when it starts, then again with the same `id` when it ends. An effect
put back right after its end loses it again: the last message with an `id` is right.
When only the amount changes, as during Furina's burst, one `buff` ends and another
starts at the same moment.

| Field | Content |
|---|---|
| `t`, `until` | From when to when. `t` is negative for a buff from before the fight, `until` is `null` while it lasts |
| `from` | The character it comes from, or `null` if the game does not say, as for a reaction |
| `to` | The character or the enemy who has it. Only an enemy has a `number` |
| `name` | The talent, weapon, artifact set or reaction, in Aaru's language, or `null` |
| `origin` | `attack`, `skill`, `burst`, `passive`, `constellation`, `weapon`, `set`, `resonance`, `reaction`, `moonsign`, `ley_line`, `benediction`, or `null` |
| `origin_id` | The number of the constellation, or the game's ID of the weapon, set or benediction of the Spiral Abyss |
| `effect` | Hash of the effect's internal name, as in [genshin-fight](fight-format.md) |
| `stats` | What it changes: `stat`, such as `atk%`, `crit_rate`, `pyro_damage` or `cryo_resist`, and `value`: 0.2 is 20%, `null` if unknown. `atk`, `hp`, `def`, `em` and `flat_damage` are in points. With `attacks` or `elements`, only for these hits, and with `reactions`, only for the damage of these reactions |
| `on_field` | `true` if it only counts while `to` is on the field, `false` if only while off it, `null` if always |
| `hits` | How many hits it is for, or `null`. The buff ends with the last one. Characters can share them: each has a `buff` of its own |
| `stacks` | How many stacks give these amounts, for Stellar-Conduct's field: 0 to 12, or `null` |
| `on_cryo` | `true` if it only counts for hits with `on_cryo` |
| `only` | For some hits only: `against` if the enemy must be under another effect of the same character, `some_attacks` if only a part of the character's attacks get it, `boosted` if a reaction must raise the hit, `enemy` if it depends on the state of the enemy, or `null` |

The `buffs` of a hit are all those active when it landed, whether they matter to it or
not. Those for a number of hits, or for some attacks only, are there when they count for
this hit. The game sometimes keeps the stats of the moment when the attack was made, and the
packets do not tell.

## Events of the game

Nothing is told about what the account already had, nor in the first seconds after the
login: [ask for it over HTTP](http.md#the-account).

| Event | Fields |
|---|---|
| `exploration` | `area` (`id`, `name`, `region`), `explored` from 0 to 1. The game only updates it now and then |
| `wish` | `time` (`2026-12-31 20:15:00`, on the clock of the game's server), `banner` (`character`, `weapon`, `chronicled`, `standard`, `beginner`), `kind` (`character` or `weapon`), `id`, `key`, `name`, `stars`, `pity`, and `luck` for a 5-star: `won`, `lost`, `guaranteed` or `null`. `pity` counts the wishes that Aaru knows of |
| `achievement` | `id`, `name`, `description`, `primogems` |
| `item` | `id`, `name`, `gained`, and `count`: how many the player now has. Weapons and artifacts are not included |
| `character` | `character`, `new` (just obtained), `level`, `ascension`, `constellations`, `talents` (attack, skill, burst, without the constellations' bonus) |

### `gear`

Sent with all that the character wears from now on, when a weapon or an artifact is put on,
taken off or raised. A swap between two characters gives one `gear` for each. While the game
changes several pieces, some may be sent one after the other: the last one is right.

| Field | Content |
|---|---|
| `character` | Who wears it |
| `weapon` | `id`, `key`, `name`, `stars`, `level`, `ascension`, `refinement` from 1 to 5 |
| `artifacts` | From 0 to 5 of them: `slot` (`flower`, `plume`, `sands`, `goblet`, `circlet`), `set` (`id`, `key`, `name`), `stars`, `level` from 0 to 20, `main`, `substats`, and `locked_substats`: those that do not count until the artifact is raised |

`main` and each substat are a `stat` and a `value`, named as in `stats` of a [buff](#buffs):
0.466 is 46.6%, and `atk`, `hp`, `def` and `em` are in points. `key` is the name in the GOOD
format.

## Packets, for debugging

Only for working on Aaru: normal builds cannot do this, and have no such setting.
Every other message is made field by field, without the UID or the nickname.

In a build made with `--features aaru/debug`, and with debug mode on in the
settings, a tool that adds `&packets=1` to the address, with the key,
also gets every decrypted packet, in JSON only, as the lines that `record` writes:

- `command`: `time`, `dir` (`sent` or `received`), `command_id`, `header_len`,
  `size`, `data` (the message in base64, without its header);
- `connection`, `key_error`, `login_missed`, `incomplete`: how reading the session goes.

They hold the account's data, such as the UID and nickname, other players' too, and
change with every game version: do not build a tool on them.

`"withheld": true` marks a message left out because it may give access to the
account: everything from the start of a login until the characters arrive, and
whatever looks like the key of one of the game's web pages, such as the wish
history. This relies on known words: do not share these packets.

`listen` prints it all in a terminal, takes the address from Aaru's settings, and
reconnects when Aaru restarts. Its output can be given to `analyze`:

```
listen --packets > captures\debug.jsonl
```

From another computer, go through SSH: `ssh -L 22780:127.0.0.1:22780 user@host`.

## License

This document, `http.md`, `websocket-example.html` and `aaru.proto` are under the [MIT license](LICENSE-MIT):
copy what you need into your tool. The rest of Aaru is under the GPL.
