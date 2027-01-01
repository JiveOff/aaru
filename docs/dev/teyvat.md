# Sending the account to Teyvat.me

A fan site that follows an account over time (https://teyvat.me). A first try, off by default. Its contract: https://teyvat.me/developers, and its public code
(github.com/tawan475/teyvat.me-tracker, MIT), read at commit `13ce38f`.

The maintainer tried it on Windows, with the real game and the real site, on 2026-12-30: the account
arrived. Do not send anything to the real site from a test, nor without the maintainer's agreement.

## What goes

- `crates/aaru-core/src/export/leyline.rs` makes the file: GOOD version 3 with the site's additions, called Leyline
  (`gi_*`). `source` says "Aaru": never pass for Teyvat.me Capture.
- The player chooses the parts (`Part`). Those left out are named in `gi_off`, for the site not
  to take them for empty. The UID always goes, since it says whose account it is. The profile
  is the only part off by default: it has words written by the player.
- The spare artifacts of the rarities hidden on the Artifacts page do not go (`HiddenRarities`).
  Changing them does not send a whole file again: the site limits how many it takes in a day. The
  live sync removes them, otherwise the next login does.
- Not sent, though the format has a place for it: teleport points (it wants the revealed areas
  with them, which Aaru does not know), endgame, wishes, the progress of unfinished
  achievements, and the experience of artifacts.

## When

- `crates/aaru/src/teyvat.rs`: only while the game is connected, never a saved account nor a
  recording. The whole file once per login, once the account has not changed for 5 s.
- With the live sync, then only what changes: `Shared::changes` gives a "GOOD-X-delta". At most
  one every 15 s, or 5 s when the site says that one of its pages shows the account.
- `Sync` in `crates/aaru-core/src/export/teyvat.rs` decides, without clock nor network of its own. A delta that failed goes
  again as it was: the site may have stored it, and ignores another one with the same number.
  When the site is lost, or asks for it (`collapse`), the whole file goes again.
- Before the first file of a login, `verify-key` tells whose key it is. A key for a single
  account takes any file, even that of another UID: Aaru refuses to send it.

## The chests

- They take a way of their own, `POST /api/irminsul/chests` (`LeylineChests` in the site's format,
  read at commit `3131c25`), once the file of the login is stored: the site has no account before. Only if
  `verify-key` says `upload.liveChests`. Apart from the live sync. On by default (maintainer,
  2026-12-31), also for those who already sent their account with 0.1.5.
- `ChestLog` in `crates/aaru-core/src/export/teyvat/chests.rs` decides: an opening goes within a
  second, one message every 5 s at most (the site takes 20 a minute), with the closed chests seen since. Those alone
  start nothing: the format asks for it. What is only news goes; the same after a failure.
- Only what the game showed since this login, as the format says. Never a chest marked by hand, nor
  one "probably opened". What was opened before the login stays here. What a chest gave is not sent: Aaru does not read it.
- Only the objects that the format names, with the level of their model (`data/chest_tiers.json`):
  neither the Mora chests nor the oculi.
- Only in the player's own world. In someone else's, their chests come 1 to 6 s before anything
  names them, says Teyvat.me Capture: `hosts.rs` reads the owner in the game's own questions about
  the scenes, and holds the chests for 15 s after a loading screen that brought no question. The
  questions are known by their shape, not by a number. Never tried in co-op.
- The site counts them in the figures of all players, without a name, unless the player turns that
  off there.

## The key

- An import key, made by the player on the site: `gdt_uk_` for all their accounts (Settings, under
  "Teyvat.me Capture (all accounts)", which misled a tester into making a token), or
  `gdt_ik_` for one. Kept by `crates/aaru-core/src/online/secret.rs`: the Credential Manager of Windows, elsewhere a file
  with mode 0600. Its `Debug` hides it. Removed with the data when Aaru is uninstalled.
- Signing in (OAuth, with PKCE and `http://127.0.0.1:<port>/callback`) would replace it. On
  2026-12-30, the site only accepts the client identifier of Teyvat.me Capture, which is not ours to
  use. The maintainer asked them for one. Only `Site::sign` and the addresses would change.
- A personal token (`gdt_pat_`) can send a file, but not the deltas. Pasted as a key, it is refused
  before anything is sent, with words that say where the key is.

## The points of its map

`crates/aaru-core/src/map/teyvat_map.rs` adds what the player marked on the site's map to `ticks.json`, including what
they brought there from the official map. It never takes a point away.

- Only `GET /api/v1/accounts/{id}/map-marks` gives them, and only to a personal token: neither the
  import key nor signing in can. The token reads everything the player has there, so the window of
  the Map page takes it from the clipboard, never shows it, and drops it after two requests.
- Unless "Keep them up to date" is on (`Sending::follow`, off by default): the token is then kept beside the
  key, and `crates/aaru/src/teyvat/points.rs` reads again every 5 minutes during the game, as the
  site asks, and every 30 otherwise, with `If-None-Match`. A refused token is not tried again. Turning it off
  forgets the token.
- What Teyvat.me Capture recorded (`map-chests`) is not in the public API: the window and the settings
  say so.
- The site numbers the points itself. `tools/build_marks.py` takes its table to the numbers of the
  official map (`self-host/map-import-ids.json`, MIT). A number is never given again, so an old table
  only lacks the newest points: they are left out in silence.
- That table has neither waypoints, statues nor domains, apart from 17 gates of Teyvat.
- The site does not say what a point is. With the images on, the official map's list tells which are
  chests and oculi; otherwise they all count among the "other points", and still show as ticked.
- The page of the settings has a button that opens that window on its Teyvat.me tab. HoYoLAB is the
  other tab, open by default. What is pasted decides: a token or a list opens its own tab.
- Pasting a list of the official map replaces that whole map, with the points that came from here.

### The other way, not done

- Their public API only reads the marks (`GET`). The site changes them with a route of its own, behind
  the session of the browser: not for us.
- The chests go by themselves, see above.

## Trying it

A debug build with `AARU_TEYVAT_PORT=<port>` sends to `http://127.0.0.1:<port>/api` instead,
recordings included, and reads the points of the map there. The tests of `crates/aaru-core/src/export/teyvat.rs`, `crates/aaru-core/src/map/teyvat_map.rs` and `crates/aaru/src/teyvat.rs` have a small server
of their own.
