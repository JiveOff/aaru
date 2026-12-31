# HTTP for other tools

Aaru answers over HTTP on the same port and with the same key as its
[WebSocket](websocket.md): the WebSocket tells what happens, HTTP is for what a tool asks
once, such as past fights. Turn both on under Settings, Tools: that page gives the address,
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

## Rules

- Only `GET`. Nothing can be changed, and nothing reaches the game.
- The key goes in the address, `?key=<key>`, or in a header, `Authorization: Bearer <key>`.
  When the user does without it, it follows the
  [rules of the WebSocket](websocket.md#rules): programs, and the pages of a local server.
- Answers are in JSON. An error is `{ "error": "..." }`: 401 for a wrong key, 404 for what
  does not exist or is not known yet, such as `/state` just after Aaru opens.
- Web pages may read the answers, if they have the key.
- Ignore the fields you do not know. `api` goes up when something existing is removed or
  changes meaning.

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

## License

This document and `openapi.json` are under the [MIT license](LICENSE-MIT), like [websocket.md](websocket.md).
