# WebSocket for other tools

Aaru can tell other programs on the same computer what happens in the game: an
overlay in OBS, a web page, a script. Turn it on under Settings, Tools, then copy
the address shown there:

```
ws://127.0.0.1:22780/?key=<key>
```

[websocket-example.html](websocket-example.html) is a complete tool in one page:
open it with `#` and the address at the end, and it shows the current DPS.

## Rules

- Tools only listen. Whatever they send is ignored, and nothing reaches the game.
- Only programs on this computer can connect. Any web page open in a browser may
  try to, which is why the key is required: without it, the answer is HTTP 401.
  Aaru never shows the key in its window, only copies it.
- Every message is a JSON object in one text frame, with a `type`, unless the tool
  asks for [protobuf](#protobuf). Ignore the
  types and fields you do not know: new ones may come. `api`, in `hello`, goes up
  when something existing is removed or changes meaning.
- `null` means unknown, or that there is none.
- On connecting, a tool gets `hello`, then the last message of each other type, in
  any order. After that, it gets a message when something changes, at most about
  five times a second for each type (packets aside).
- The connection closes when Aaru does, when the key or a setting changes, or when a
  tool falls too far behind. Connect again after a second or two.

Characters are `{ "id", "key", "name" }`: the game's ID, the name in the
[GOOD](https://frzyc.github.io/genshin-optimizer/) format, which never changes, and
the name in Aaru's language.

Chrome asks the user's permission before a public website reaches a program on the
computer (WebSockets included, planned from version 147).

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
  if (fight) console.log(fight.dps);
};
```

Names and values are those described below. Two differences: the type is the field of
`Message` that is set, and an unknown value is absent instead of `null`.

## `hello`

`app`, `app_version`, `api` (now 1), `game_version`, and `packets`: whether this
connection gets the game's packets.

## `state`

| Field | Content |
|---|---|
| `status` | `starting`, `waiting` (game closed), `opened`, `connecting`, `playing`, `login_missed` (the game was already logged in: restart it), `key_lost` (unreadable session), `replay`, `failed` |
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
| `seconds`, `damage`, `dps` | For everyone, unattributed damage included |
| `absorbed` | What the enemies' shields took, not in `damage` nor `dps`, whatever Aaru's own window shows |
| `characters` | Highest damage first. Each has also `damage`, `dps`, `hits`, `crits`, `best`, `absorbed`, and `ally`: `true` for another player's character |
| `enemies` | `id`, `name`, `level`, `hp`, `max_hp`, and `resistances` as in [genshin-fight](fight-format.md) |

## `fight_end`

`started`, and `log`: the whole fight, hit by hit, in the
[genshin-fight](fight-format.md) format, without the gear. If the fight resumes, a
new `fight_end` with the same `started` replaces the previous one.

## Packets, for debugging

Only for working on Aaru: normal builds cannot do this, and have no such setting.
Every other message is made field by field, without the UID or the nickname.

In a build made with `--features aaru/debug`, and with debug mode on in the
settings, a tool that adds `&packets=1` to the address
also gets every decrypted packet, in JSON only, as the lines that `record` writes:

- `command`: `time`, `dir` (`sent` or `received`), `command_id`, `header_len`,
  `size`, `data` (the message in base64, without its header);
- `connection`, `key_error`, `login_missed`: how reading the session goes.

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
