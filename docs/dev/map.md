# Map page and chests

- `src/world.rs` follows what the server announces around the player: chests (`appear`),
  their state (`object_state`), their opening (`chest_opened`), and the player's position,
  which the game itself sends about twice a second in its combat batches.
- A chest is known by its group and config numbers: the same for everyone, at every login.
  The entity number only lasts until the next loading screen.
- An opened chest is no longer announced (seen after two returns, 2026-12-29). The absence of
  a chest proves nothing alone: a puzzle may hide it. So the map says "not checked yet".
- States seen: 0 ready, 101 locked by a camp, 102 opened. Any other one counts as locked.
- `scene.place` above 1 is taken as someone else's world, whose chests are ignored. Guess:
  seen in the Wonderland's lobby, never in co-op.
- `data/chests.json` (`tools/build_chests.py`) gives the kind of each object of the game. Many
  objects of type `Chest` are not chests: investigation spots, junk.
- Chests are saved per account, in `chests.json`. Positions are the game's.

## The official map

- One map per world (`MAPS` in `src/map.rs`), found from the scene number of the game. The page
  changes map when the player arrives in another world; a domain leaves the last one. A menu
  shows the others by hand.
- `scale` and `shift` were fitted on the waypoints: their position in the game comes from
  `BinOutput/Scene/Point/scene<N>_point.json` of animegamedata2, the one on the map from the
  site (`label_ids=3`). Checked in game: Teyvat, and the change of world. The Temple of Space is drawn at 0.95 pixel
  for a metre, the Frost Moon at 0.57.
- `src/map.rs` turns the game's coordinates into the map's, and matches its chests with those
  of the game: same kind, 25 m at most. Its points were placed by hand.
- The background is made of 256-pixel images at five levels, downloaded like the other images
  (`src/images.rs`), in a folder named after the version of the map. When HoYoverse changes
  the map, its version changes too: update `MAPS`, all its numbers coming from the site's
  `v3/map/info` (`detail_v2`).
- The list of chests is asked the first time a map is shown, never saved.
- `app/src/view/map.rs` decodes the images in sight, 256 KB each, and paints them itself: not
  through `picture`, as GPUI's elements cannot draw their edge. The same rule applies: 32 MB
  kept (`pictures::too_many`), besides those on display, and nothing once the page is left.

## Not done

Chests opened before Aaru, puzzles.
Not checked: position on a boat, on a saurian or while swimming; co-op.
