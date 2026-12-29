# Map page and chests

- `src/world.rs` follows what the server announces around the player: chests (`appear`),
  their state (`object_state`), their opening (`chest_opened`), and the player's position,
  which the game itself sends about twice a second in its combat batches.
- A chest is known by its group and config numbers: the same for everyone, at every login.
  The entity number only lasts until the next loading screen.
- An opened chest is no longer announced (seen after two returns, 2026-12-29). The absence of
  a chest proves nothing alone: a puzzle may hide it. So the map says "not checked yet".
- States seen: 0 ready, 101 locked by a camp, 102 opened. Any other one counts as locked.
- The guards of a locked chest are the monsters of its group, 40 m around at most: seen for 13
  camps on 2026-12-29, the farthest guard at 17 m. A chest is unlocked with the death of the
  last one. An ambush only comes out when the player is 2 m away: no monster does not prove a
  puzzle. A group can hold several chests.
- The chest of a challenge is in its group (seen on three, 2026-12-29). One came locked when the
  challenge started, the others only at the success, ready to open: a chest that is not there
  may not have been earned yet. What starts a challenge (`challenge.starters`) is sent before:
  state 0 to do, 201 running, 202 done, still sent after a teleport and a new login;
  the map shows it (`World::challenges`). Command 8557 ends one; its field 7 is 1 on success.
- A Seelie (`seelie`) waits away from its court, which is in the same group: 0 empty, 201 when
  it arrives, 203 2 s later, with the chest. The map shows it where it was first seen, then its
  court. Seen twice; a group with several Seelies was not.
- State 103 was seen on 3 chests without anything else in their group: another lock, unknown.
- `scene.place` above 1 is taken as someone else's world, whose chests are ignored. Guess:
  seen in the Wonderland's lobby, never in co-op.
- `data/chests.json` (`tools/build_chests.py`) gives the kind of each object of the game. Many
  objects of type `Chest` are not chests: investigation spots, junk.
- Chests are saved per account, in `chests.json`, challenges in `challenges.json`. Positions are the game's.

## Where the player went

- `src/trail.rs` keeps the position in `trail.jsonl`, one file per account: a stretch per
  line, ended by a teleport, a loading screen or two minutes. Only the points that change
  the line stay, 1.5 m at most from the walk. A setting turns it off, and the page erases it.
- 17 KB for an hour, measured on a made-up walk (runs and fights, nearly no pause), not on a
  real session: about 17 MB for 1,000 hours.
- `Trail` only holds what was walked since Aaru was opened. The page reads the rest from the
  file when it is opened, and lets it go when it is left.
- A cut without a loading screen is a jump of more than 60 m between two positions. A boat or
  a saurian that sends no position leaves a gap, or a straight line under 60 m.
- In someone else's world, the walk is recorded too: it is still the player's.
- Drawn in advance on transparent images laid over the map, away from the window's thread
  (`app/src/view/map/ink.rs`): as shapes, 1,000 hours took a second for each frame. What
  was walked since they were made is drawn as shapes. `app/src/view/map/trail.rs` decides
  which images to show: the ones before stay until those of the new zoom are all there.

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
