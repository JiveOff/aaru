# After a game update

A new version comes out about every six weeks, on a Wednesday, at about 03:00 UTC.
The public data of 7.1, 7.2 and 7.3 came out on the Monday before.

**This repository is public, and the data describes characters that are not out yet.
Until the patch is out, push nothing made from it: no commit, no branch, no pull
request, no name of what is new, and no newer
`tools/sources.toml`: every build would take the new data.** Try everything locally, and rebuild on the day.

## What needs whom

| What | How | When |
|---|---|---|
| Names, zones, gear, materials, enemies, achievements, exploration, endgame, costs, where damage comes from, hits of a string, list of images | `tools/update.py --latest` | As soon as the data is public |
| Banners (50/50 won or lost) | The commit of `[banners]` in `tools/sources.toml`, changed by `--latest` | Filled in by hand on paimon.moe, sometimes days later: change it again |
| Characters known to gcsim | The commit of `[gcsim]`, likewise | When gcsim adds them: change it again |
| Picture of a new region | `IMAGES` in `tools/build_zones.py` | By hand, if there is one |
| Characters whose skill replaces their attacks | `FORMS` and `STANCES` in `tools/build_steps.py` | By hand, for each new character, then checked in a fight |
| Hits that count as Lunar or Stellar | `NESTED` in `tools/build_direct.py` has a name that changes with every version: the actions of `DoActionBySelectTargetsInShape` | By hand, then checked in a fight |
| Highest exploration known per area | `config/exploration_max.toml` | By hand, once genshin-anomaly has the new areas. It has none of the special ones: those come from the highest points known. If it is no longer kept up, leave the table as it is: an area without a line only shows its true percentage |
| Packet numbers | `config/protocol.toml` | **Needs a recording made on the PC**, once the patch is out |
| Key of the login | `keys/gi.json` | Only if `record` asks for it |
| Publishing | `docs/releases.md` | Only the maintainer can push the tag and sign |

## 1. Before the patch: try the data

```bash
cp -r data /tmp/data-before
python3 tools/update.py --check
python3 tools/update.py --latest
cargo test -p aaru-core --locked
```

- `git diff --no-index --stat /tmp/data-before data` should mostly show additions. Whole tables that disappear
  mean that a field was renamed: some names are obfuscated and change with every
  version. Fix the script, never the data.
- A script that finds nothing stops, and so does `update.py`. A fix to a script can be
  pushed before the patch, as long as neither the code nor the message names anything new.
- Go back afterwards: `git checkout -- tools/sources.toml`, then `python3 tools/update.py`.

## 2. On the day: the data

Run `update.py --latest` again, since the data often changes with the patch, then open a
pull request with `tools/sources.toml`: `data/` itself is not in Git, so describe there what
changed in it. Everything is compiled into `aaru.exe`, so players only get it with a new
version of Aaru.

The names can be published without waiting for the packet numbers, but Aaru may not
read the new version of the game until they are fixed.

## 3. On the day: the recording

First open Aaru as it is and play a little. If zones, fights and characters all show,
the numbers have not changed: only step 4 is left.

Otherwise, on the PC, with the game and Aaru closed, in an **administrator** terminal,
from the project folder:

```bat
cargo run --release --bin record
```

Start the game once it says "Start the game now". Type a word and Enter just before each action: it
puts a marker in the recording. `q` and Enter stops it. About ten minutes:

| Marker | Action | Finds |
|---|---|---|
| `login` | Log in, then stand still for 30 s | `avatars`, `items`, `team`, `exploration`, `achievements`, `profile`, and the background noise |
| `A` / `B` | Cross the border between two regions on foot, three times each way, one marker after each crossing | `area` |
| `teleport` | Teleport to another region | `scene` |
| `domain` | Enter a domain, then leave it | `dungeon` |
| `fight` | Fight one enemy with a lot of HP, using every character's attack, skill and burst. Note two or three damage numbers and the time | `union`, `combat`, `hit`, `entity`, `ability`, `cast`, `reaction`, `engaged`, `props`, `stats` |
| `shield` | Hit an enemy that has a shield, if one is close by | `absorbed` in `[hit]` |
| `equip` | Swap a weapon or an artifact between two characters | `equip`, `stats` |
| `talent_set` | Resonate with another element at a Statue of The Seven, with the Traveler | `gear.json` for the numbers of the sets |
| `profile` | Change the picture, the namecard and the signature | `new_picture`, `new_card`, `new_signature` |
| `wonderland` | Enter the Miliastra Wonderland and do the DPS test | `wonderland`, `stage`, `stage_timer` |
| `wish` | Only if a wish was going to be made anyway | `wish` |

If `record` says "no dispatch key is baked in" right after the login, stop there:
refresh `keys/gi.json` first (`keys/README.md`), and see whether a newer
auto-artifactarium exists (`vendor/auto-artifactarium/AARU.md`). Then record again.

## 4. Finding the numbers

The recording holds account data: it stays on the PC and is read there, with `analyze`
(its modes are described at the top of `crates/aaru-core/src/bin/analyze.rs`). It prints numbers only.

1. Start with `area`: `analyze <file> A B` ranks the pairs of messages that carry the
   same zone on each side.
2. For a fight, `--find` looks for the damage numbers read on screen; `--fights x`
   then replays everything and compares it with the HP lost.
3. Change `config/protocol.toml`, `game` included. `analyze --fights` and `presence` read
   it from the project folder: no rebuild is needed to try a number.
4. Copied to `%APPDATA%\Aaru\protocol.toml`, the same file fixes an installed Aaru,
   until a version built for a newer game replaces it.
5. The characters and the inventory at login are decoded by auto-artifactarium, from
   the shape of the messages: their fields are not in this file.

Then check `FORMS` against the recorded fight, and publish (`docs/releases.md`).
