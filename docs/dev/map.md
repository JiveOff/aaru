# Map page and chests

- `src/world.rs` follows what the server announces around the player: chests (`appear`),
  their state (`object_state`), their opening (`chest_opened`), and the player's position,
  which the game itself sends about twice a second in its combat batches.
- A chest is known by its group and config numbers: the same for everyone, at every login.
  The entity number only lasts until the next loading screen.
- An opened chest is no longer announced (seen after two returns, 2026-12-29). The absence of
  a chest proves nothing alone: a puzzle may hide it. So the map says "not checked yet".
- States seen: 0 ready, 101 locked by a camp, 102 opened, 104 locked by brambles to burn
  (seen once, alone in its group, 0 once they burnt, 2026-12-29). 105 frozen and 106 under
  rock follow the game's order of states: not seen. Any other one counts as locked.
- The guards of a locked chest are the monsters of its group, 40 m around at most: seen for 13
  camps on 2026-12-29, the farthest guard at 17 m. A chest is unlocked with the death of the
  last one. An ambush only comes out when the player is 2 m away: no monster does not prove a
  puzzle. A group can hold several chests.
- The chest of a challenge is in its group (seen on three, 2026-12-29). One came locked when the
  challenge started, the others only at the success, ready to open: a chest that is not there
  may not have been earned yet. What starts a challenge (`challenge.starters`) is sent before:
  state 0 to do, 201 running, 202 done, still sent after a teleport and a new login,
  and for the challenges done long before Aaru (six of them, 2026-12-29);
  the map shows it (`World::challenges`). Command 8557 ends one; its field 7 is 1 on success.
- A Seelie (`seelie`) waits away from its court, which is in the same group: 0 empty, 201 when
  it arrives, 203 2 s later, with the chest. The map shows it where it was first seen, then its
  court. Seen twice; a group with several Seelies was not. The same Seelie has three courts
  (`courts`): the one of the desert of Sumeru was missing, and its Seelies stayed to do. Seelies of
  another kind (warming, Electro) are not followed.
- An oculus is followed like a chest (`Kind::Oculus`, by the item it gives): sent while it is to
  take, removed with reason 6 when picked up (5: too far), then never sent again. Only the
  Anemoculus was seen (2026-12-29); the objects of the others come from their name.
- A pile of rocks (`rocks`) in the group of a chest: locked until it is broken. Seen once.
- State 103 was seen on 3 chests without anything else in their group: another lock, unknown.
- `scene.place` above 1 is taken as someone else's world, whose chests are ignored. Guess:
  seen in the Wonderland's lobby, never in co-op.
- `data/chests.json` (`tools/build_chests.py`) gives the kind of each object of the game. Many
  objects of type `Chest` are not chests: investigation spots, runes.
- Chests are saved per account, in `chests.json`, challenges in `challenges.json`. Positions are the game's.

- How far the game sends an object depends on its `visionLevel` in `GadgetExcelConfigData`:
  without one, 80 to 100 m on each axis (squares of 20 m); `LITTLE_REMOTE`, 160 to 200 m (squares
  of 40 m). Unguarded chests and Mora chests are in the first case, locked chests and most
  starters of challenges in the second. The range of the radar only hides what is farther.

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
- The Mora chests are not with the other chests of the site but in the group 51, "Experience", as
  eight kinds by region (`MORA_CHESTS`): 2,008 in Teyvat. Asking that group too makes 5.8 MB
  instead of 2.6. The ten seen in game, in Fontaine, Sumeru and Natlan, are 2 to 7 m from a point of
  the right kind. Nod-Krai, Frost Moon and Snezhnaya are known by name only.
- The floating crates are search points (`SearchPoint_OnWater`, 70210105), "Wooden Mora Chest" on the
  site: of 289 placed in the open world, 258 are 25 m at most from one of its points. Never seen in
  a recording, nor their opening.
  Too many: off until turned on (`MapFilters::mora`), on the map and on the radar; still counted.
- Everything else on that map is listed by the page under the groups of the site, folded, with
  their names and numbers, so a new kind appears by itself. All but the teleport points are off at first, and kept in the settings: the points of
  a kind are asked when it is turned on, once per map, and never saved. The site only gives the
  points of whole groups: asked for a kind alone, it answers nothing. The heaviest one, the
  materials of Teyvat, makes 6 MB.
- Below one pixel for a metre, the points of a kind that are close to each other are drawn as a
  pile with their number (`piles` in `site.rs`); a click on it zooms in.
- The teleport points (labels 2, 3 and 154) are the exception, asked by Antoine on 2026-12-29: on
  until turned off (`MapFilters::gates_off`), with their own icon, gray when the account does not
  have them, and never gray before Aaru has seen a login. Below half a pixel for a metre, one
  stands for each square of 18 pixels at least, a statue or a special one first (`spread`).
- The other kinds of that group are the special points: Jade Chamber, palaces, meeting points...
  (`SPECIALS` in `src/routes.rs`, with their icons: a new kind of the site must be added there).
  They show only when the account has them, asked by Antoine the same day, and so does their kind
  in the list. The site leaves out the Spiral Abyss, the Imaginarium Theater and the Stygian
  Onslaught: these come from the game's data (`ENDGAME`), when unlocked too.
- Checked against field 15 of 5429 for a full account, 942 numbers in Teyvat: all 28 special ones
  are shown. The rest that is not on the map is boats, shops, doors and one point without an icon.
  Field 3 lists ended events and places of quests: not read.
- `v1/map/point/info` gives what a player wrote about a point, often nothing: asked when the
  point is chosen. For a chest locked by something unknown, it is the one of the nearest puzzle, 25 m at most, which also says
  what may lock it when the game does not: "Sealed Chest" at 6 m from the one under brambles.
- The puzzles are the group 186 of the site, whose names are asked too, in the player's language.
  The game does not say whether most are solved: the map only shows where they are. A challenge
  or a Seelie that the game has shown replaces its point.
- `app/src/view/map.rs` decodes the images in sight, 256 KB each, and paints them itself: not
  through `picture`, as GPUI's elements cannot draw their edge. The same rule applies: 32 MB
  kept (`pictures::too_many`), besides those on display, and nothing once the page is left.

## Names on the map

- `src/regions.rs` asks the site for its names (`v1/map/map_anchor/list`), in the player's language:
  the regions of each map, and the places inside, each with the rectangle that it covers. The name goes
  in the middle of it. Never saved. A kind of `area_id` is a nation, which the site does not name: the
  name comes from `zones.toml`, by the name of any of its regions. Only Teyvat has nations.
- `app/src/view/map/names.rs` shows the nations below 0.06 pixel for one of the map, the regions up
  to 0.3, then the places. A region that the site does not divide stays with the places.
- A name waits until no wider one is in its way: the zoom from which it has room is worked out once,
  so that nothing comes or goes while the map is dragged. They are drawn over the points, which can
  still be clicked through them.

## Points ticked on the official map

- `src/ticks.rs` reads what the player pastes: the page `v1/map/point/mark_map_point_list` of a map,
  which answers the account that the browser is signed in as. The player opens it, copies it and
  pastes it in the window of `app/src/view/map/import.rs`. Aaru never asks for it, and has neither
  the password nor the cookies: do not change that. HoYoLAB is signed in to from the page of the map.
- Asked signed out, it answers `retcode` -2004. An empty list does not say which map it is for.
- Its `point_id` is the `id` of the points of the site: checked on a real list of 4,602 points of
  Teyvat, 2026-12-30, all known. `fresh_end_time` was in 2042 for all of them: not read.
- Kept per account in `ticks.json`, number and kind of each point. Pasting a map again replaces it.
  Teleport points are left out: the game tells which ones the player has.
- A ticked point shows as opened, only where the game has shown nothing: a chest that the game
  sends takes the place of its point (`Map::unseen`). A point that is not ticked proves nothing.

## Probably opened

- Only for the Mora chests: any other can be hidden by a puzzle, and one opened before Aaru is never
  sent. `State::LikelyOpened` is for display: never save it, an older Aaru could not read the file.
- `World::settled` gives the player once they have been followed for 5 s without a teleport nor a
  silence. `src/passed.rs` then keeps their cell of 20 m, in `passed.json` for each account: under the
  same switch as the trail, and erased with it.
- A point of the official map that the game has not shown, 3 cells at most from one of these, is
  probably opened. The game sends up to 4: one is left for points placed by hand. Not below the
  surface (`Spot::floor`): the effect of the height is not known.
- A Mora chest already sent, still to take, but absent for a player who is near is `missing`.
- The game has the last word: sent again, the chest is to take. Turning the opened chests off or on
  does the same to these; their own switch shows them alone.

## Points marked as found

- A button on the card of a chest, an oculus, a puzzle, a challenge or a Seelie. The other points of
  the official map have none: most of them grow back.
- A point that the game has not shown goes in `found.json` (`src/found.rs`), apart from `ticks.json`:
  pasting a list again would erase it.
- What the game has shown keeps its state from before in `marked`, to take it back. The game has
  the last word: sent again, a chest is to take again.

## Not done

Chests opened and oculi taken before Aaru, unless they were ticked on the official map; which chest a puzzle gives.
Not checked: position on a boat, on a saurian or while swimming; co-op.
