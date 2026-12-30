# Sending the account to Teyvat.me

A fan site that follows an account over time (https://teyvat.me). A first try, asked by Antoine
on 2026-12-30, off by default. Its contract: https://teyvat.me/developers, and its public code
(github.com/tawan475/teyvat.me-tracker, MIT), read at commit `13ce38f`.

**Never tried on the real site**, nor against their own server: only against a stand-in on the
same computer. Nor with the real game, nor on Windows. Do not send anything to the real site
without Antoine's agreement.

## What goes

- `src/leyline.rs` makes the file: GOOD version 3 with the site's additions, called Leyline
  (`gi_*`). `source` says "Aaru": never pass for Teyvat.me Capture.
- The player chooses the parts (`Part`). Those left out are named in `gi_off`, for the site not
  to take them for empty. The UID always goes, since it says whose account it is. The profile
  is the only part off by default: it has words written by the player.
- Not sent, though the format has a place for it: teleport points (it wants the revealed areas
  with them, which Aaru does not know), chests, endgame, wishes, the progress of unfinished
  achievements, and the experience of artifacts.

## When

- `app/src/teyvat.rs`: only while the game is connected, never a saved account nor a
  recording. The whole file once per login, once the account has not changed for 5 s.
- With the live sync, then only what changes: `Shared::changes` gives a "GOOD-X-delta". At most
  one every 15 s, or 5 s when the site says that one of its pages shows the account.
- `Sync` in `src/teyvat.rs` decides, without clock nor network of its own. A delta that failed goes
  again as it was: the site may have stored it, and ignores another one with the same number.
  When the site is lost, or asks for it (`collapse`), the whole file goes again.
- Before the first file of a login, `verify-key` tells whose key it is. A key for a single
  account takes any file, even that of another UID: Aaru refuses to send it.

## The key

- An import key, made by the player on the site: `gdt_uk_` for all their accounts (Settings), or
  `gdt_ik_` for one. Kept by `src/secret.rs`: the Credential Manager of Windows, elsewhere a file
  with mode 0600. Its `Debug` hides it. Removed with the data when Aaru is uninstalled.
- Signing in (OAuth, with PKCE and `http://127.0.0.1:<port>/callback`) would replace it. On
  2026-12-30, the site only accepts the client identifier of Teyvat.me Capture, which is not ours to
  use. Antoine asked them for one. Only `Site::sign` and the addresses would change.
- A personal token (`gdt_pat_`) can send a file, but not the deltas.

## Trying it

A debug build with `AARU_TEYVAT_PORT=<port>` sends to `http://127.0.0.1:<port>/api` instead,
recordings included. The tests of `src/teyvat.rs` and `app/src/teyvat.rs` have a small server
of their own.
