# HTTP for other tools

Aaru answers over HTTP on the same port and with the same key as its
[WebSocket](websocket.md): the WebSocket tells what happens, HTTP is for what is already
there, such as past fights or the characters. Both speak of the same things with the same
fields. Turn both on under Settings, Tools: that page gives the address,
and examples to copy, with the answers of your own Aaru.

[openapi.json](openapi.json) describes it all in [OpenAPI](https://www.openapis.org) 3.1, to
make a client in your language or to open it in a tool such as Swagger UI, Bruno or Postman.

```
curl "http://127.0.0.1:22780/fights?key=<key>"
```

| Address | Answer |
|---|---|
| `/` | `app`, `app_version`, `api` and `game_version`, as in `hello` |
| `/state` | The last [`state`](websocket.md#state): place, team, character on the field |
| `/fight` | The current [`fight`](websocket.md#fight), or the last one |
| [`/fights`](#fights) | The finished fights, with their totals |
| [`/fights/<started>`](#one-fight) | A whole fight, hit by hit |
| [`/characters`](#the-account) | The player's characters |
| [`/items`](#the-account) | Materials and currencies |
| [`/wishes`](#the-account) | The wishes, newest first |
| [`/achievements`](#the-account) | Every achievement, done or not |
| [`/exploration`](#the-account) | How much of each area is explored |
| [`/access`](#asking-for-access) | Asks the player for a key |

A key gives access to all of it. The UID and the nickname are in none of these answers.

## Rules

- Only `GET`, but to [ask for access](#asking-for-access). Nothing can be changed, and nothing reaches the game.
- The key goes in the address, `?key=<key>`, or in a header, `Authorization: Bearer <key>`.
  When the user does without it, it follows the
  [rules of the WebSocket](websocket.md#rules): programs, and the pages of a local server.
- Answers are in JSON. An error is `{ "error": "..." }`: 401 for a wrong key, 404 for what
  does not exist or is not known yet, such as `/state` just after Aaru opens.
- Web pages may read the answers, if they have the key.
- Ignore the fields you do not know. `api` goes up when something existing is removed or
  changes meaning.

## Asking for access

A tool can ask for a key of its own instead of having the player copy one. Aaru shows its name,
its description, where it comes from and a code, and the player accepts or refuses.

```
curl http://127.0.0.1:22780/access -H "Content-Type: application/json" \
  -d '{ "name": "DPS counter", "description": "Shows your DPS on a second screen." }'
```

1. `POST /access`, with `name` and `description`. The answer, 202, has `request`, `code` and
   `expires_in`, in seconds.
2. Show `code` to the player, and tell them to open Aaru. They compare it with the one there.
3. `GET /access` about once a second, with `Authorization: Bearer <request>`. `status` is
   `pending`, `denied`, or `allowed` with the `key`. A request that is no longer followed for
   90 seconds is forgotten, and any of them after ten minutes: 404.
4. Keep `key` where other programs and sites cannot read it. It works like the one of the
   settings, here and for the WebSocket, until the player takes it back: then 401. Do not ask
   again by yourself, only when the player wants it.

`request` still answers with the key until the key is used, in case an answer is lost.

- The key of a web site only works from that site (`Origin`). A page without an address, such as a
  file opened in the browser, cannot ask: 403.
- After a refusal, 429 for ten minutes, with `retry_after` in seconds: for this site, or for all
  programs. Also when three requests already wait. 403 `blocked` for a site that the player blocked.
- Before 0.1.7, 405: the player copies the address by hand.
- Connection refused: Aaru is closed, or its tools are off.

What this does not prove: any program can give the name of another, and any program can answer on
this port in place of Aaru. The code only shows that both windows speak of the same request.

## `/fights`

`{ "fights": [...] }`, newest first, for the account shown in Aaru. Earlier sessions are
included, not the fights that the player deleted, nor the one going on.

| Parameter | Content |
|---|---|
| `limit` | How many, 50 by default, 500 at most |
| `before` | Only those from before this `started`: give the last one received to get the next page |

| Field | Content |
|---|---|
| `started` | First hit, in Unix milliseconds. Identifies the fight |
| `mode` | Endgame mode, as in [fight-format.md](fight-format.md), or `null` |
| `seconds`, `damage`, `dps` | As in [`fight`](websocket.md#fight) |
| `characters` | The team, highest damage first: `id`, `key`, `name`, `damage`, `dps`, `hits`, `crits`, `best` |
| `enemies` | `id`, `name`, and `count` for several of a kind |
| `whole` | Whether Aaru still has its details. They are erased after a while, the totals stay |

## One fight

`/fights/<started>` is the fight in the [genshin-fight](fight-format.md) format, without the
gear: the same file as the export of Aaru. 404 if its details are gone.

```js
const aaru = "http://127.0.0.1:22780";
const headers = { Authorization: `Bearer ${key}` };
const { fights } = await (await fetch(`${aaru}/fights?limit=10`, { headers })).json();
const last = await (await fetch(`${aaru}/fights/${fights[0].started}`, { headers })).json();
console.log(last.events.length);
```

## The account

What Aaru shows for the account on display, even with the game closed: it learns it when the
player logs in, and keeps it. 404 until then, except for `/wishes`, whose list is then empty.

Each entry has the fields of the [event](websocket.md#events-of-the-game) that tells the same
thing live, without `type` nor what is only about that moment (`new`, `gained`).

| Address | Answer | An entry |
|---|---|---|
| `/characters` | `{ "characters": [...] }` | [`character`](websocket.md#events-of-the-game), with the `weapon` and `artifacts` of [`gear`](websocket.md#gear) |
| `/items` | `{ "items": [...] }` | `item` |
| `/wishes` | `{ "wishes": [...] }` | `wish`, and `number`: 1 is the oldest one that Aaru knows of |
| `/achievements` | `{ "achievements": [...] }` | `achievement`, and `done`, and `finished`: when, in Unix seconds, or `null` |
| `/exploration` | `{ "areas": [...] }` | `exploration` |

`/wishes` takes a `limit`, 50 by default and 500 at most, and `before`: only the wishes from
before this `number`. An imported wish that Aaru does not recognise has `id` 0, and `null` for
`kind` and `key`.

Weapons and artifacts that nobody wears are not given.

## License

This document and `openapi.json` are under the [MIT license](LICENSE-MIT), like [websocket.md](websocket.md).
