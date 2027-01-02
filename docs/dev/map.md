# Map page and chests

- `crates/aaru-core/src/map/world.rs` follows what the server announces around the player: chests (`appear`),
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
  Its pedestal has many numbers, all named `Challengestarter` in `GadgetExcelConfigData`. Seen in
  game: 70350082 to 84 and 93. 70350092, 94 and those of Sumeru and of the mirages are in the
  public scene scripts, with the same three states; with them, 274 of the 283 Time Trial Challenges
  of the official map that have a script nearby are followed, 207 before. Of those under water,
  70330658 to 660, 735 and 764 stand in Teyvat; the others are only known by their name. The ones of
  events (`PursinaActivity`, `_Keep`, `MichiaeMatsuri`) are left out, and so is `_Special204`
  (73003068): it stands four times in Natlan at state 204, and what it becomes once won is not
  known. Which number stands on the Frost Moon and the other separate maps is not checked.
- A Seelie (`seelie`) waits away from its court, which is in the same group: 0 empty, 201 when
  it arrives, 203 2 s later, with the chest. The map shows it where it was first seen, then its
  court. Seen twice; a group with several Seelies was not. A finished one stays finished: its
  court can be placed again at 0 before 203 comes, and opening the chest of its group is enough
  when the court is not known. The same Seelie has three courts
  (`courts`): the one of the desert of Sumeru was missing, and its Seelies stayed to do. Seelies of
  another kind (warming, Electro) are not followed.
- An oculus is followed like a chest (`Kind::Oculus`, by the item it gives): sent while it is to
  take, removed with reason 6 when picked up (5: too far), then never sent again. Only the
  Anemoculus was seen (2026-12-29); the objects of the others come from their name.
- A pile of rocks (`rocks`) in the group of a chest: locked until it is broken. Seen once.
- State 103 was seen on 3 chests without anything else in their group: another lock, unknown.
  The 5 seen since are all in `data/earned.json`: something gives them.
- In co-op, nothing is noted (`World::shared`), as a guest or a host: chests, challenges, harvest, steps
  of a route, "probably opened", nor sent to Teyvat.me; the radar and the route hide. The maintainer's decision. A
  guest is known by their number in the world (`scene.player`), which is not the host's (`scene.host`): seen
  in the Wonderland's lobby. A host is known by the list of pings, every second, with one line for
  each player. Without these numbers, it counts as co-op. It starts again at the next loading screen
  alone: what came meanwhile was not looked at. Never tried in co-op.
  The chests sent to Teyvat.me have a second check,
  `crates/aaru-core/src/map/world/hosts.rs`: see [teyvat.md](teyvat.md).
- `data/chests.json` (`tools/build_chests.py`) gives the kind of each object of the game. Many
  objects of type `Chest` are not chests: investigation spots, runes. The name shown in game decides,
  then the `Lv` of the file's name for the old ones without a name: some `Lv4` are Luxurious
  or Remarkable. A chest saved with a wrong kind takes the right one when the game sends it again,
  so never once it is opened.
- `data/earned.json` (`tools/build_earned.py`) has the chests that are earned, by group and config
  number (`Chest::is_earned`): those that the game's client gives an icon to when they appear or
  unlock, 5,869 in Teyvat, every region included. It is the only thing the client says about a
  chest: no file of the public game data has a position (looked for 6,284 known ones in all of
  it, 2026-12-31), and the public scene scripts stop at Sumeru.
  Checked on these scripts: 5 of 669 chests free from the start are in it, 91 % of those that start
  locked, 90 % of those created later, 1 of 134 under brambles, rocks or ice. In game, in Mondstadt
  only: 0 of 73 seen ready, 51 of 58 locked by a camp, the 5 in state 103. So one in it is earned,
  for sure; one that is not may be earned too. Not checked in game from Liyue on.
  Used for one thing: the puzzle of the official map beside such a chest is named on its card, and
  its note comes first, whatever the state of the chest. A third of the earned chests have no
  point of their own on that map, only their puzzle.
- Chests are saved per account, in `chests.json`, challenges in `challenges.json`. Positions are the game's.

- How far the game sends an object depends on its `visionLevel` in `GadgetExcelConfigData`:
  without one, 80 to 100 m on each axis (squares of 20 m); `LITTLE_REMOTE`, 160 to 200 m (squares
  of 40 m). Unguarded chests and Mora chests are in the first case, locked chests and most
  starters of challenges in the second. The range of the radar only hides what is farther.

## Where the player went

- `crates/aaru-core/src/map/trail.rs` keeps the position in `trail.jsonl`, one file per account: a stretch per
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
  (`crates/aaru/src/view/map/ink.rs`): as shapes, 1,000 hours took a second for each frame. What
  was walked since they were made is drawn as shapes. `crates/aaru/src/view/map/trail.rs` decides
  which images to show: the ones before stay until those of the new zoom are all there.

## The official map

- One map per world (`MAPS` in `crates/aaru-core/src/map.rs`), found from the scene number of the game. The page
  changes map when the player arrives in another world; a domain leaves the last one. A menu
  shows the others by hand.
- `scale` and `shift` were fitted on the waypoints: their position in the game comes from
  `BinOutput/Scene/Point/scene<N>_point.json` of animegamedata2, the one on the map from the
  site (`label_ids=3`). Checked in game: Teyvat, and the change of world. The Temple of Space is drawn at 0.95 pixel
  for a metre, the Frost Moon at 0.57.
- `crates/aaru-core/src/map.rs` turns the game's coordinates into the map's, and matches its chests with those
  of the game: same kind, 25 m at most. Its points were placed by hand.
- The background is made of 256-pixel images at five levels, downloaded like the other images
  (`crates/aaru-core/src/online/images.rs`), in a folder named after the version of the map. When HoYoverse changes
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
- The teleport points (labels 2, 3 and 154) are the exception: on
  until turned off (`MapFilters::gates_off`), with their own icon, gray when the account does not
  have them, and never gray before Aaru has seen a login. Below half a pixel for a metre, one
  stands for each square of 18 pixels at least, a statue or a special one first (`spread`).
- The other kinds of that group are the special points: Jade Chamber, palaces, meeting points...
  (`SPECIALS` in `crates/aaru-core/src/map/routes.rs`, with their icons: a new kind of the site must be added there).
  They show only when the account has them, and so does their kind
  in the list. The site leaves out the Spiral Abyss, the Imaginarium Theater and the Stygian
  Onslaught: these come from the game's data (`ENDGAME`), when unlocked too.
- Checked against field 15 of 5429 for a full account, 942 numbers in Teyvat: all 28 special ones
  are shown. The rest that is not on the map is boats, shops, doors and one point without an icon.
  Field 3 lists ended events and places of quests: not read.
- World Quests (label 52, 652 points on the seven maps, 2026-12-30): the site does not say which
  quest a point is. `config/quest_points.toml` does for 544 of them: numbers found from the
  titles in the players' notes and from where the game starts the quests, read over by hand.
  `tools/quests/match.py` guesses those of the points added since: run it after a game update.
- The game gives every quest of the player at login (26811, Archon, legend and hidden ones too,
  hardly any commission), then one at a time (27103) when received and when finished: together,
  they made exactly the next login's list. Two finished quests left the list in two days, so
  `Account::quests` never forgets one, and a quest that is not there may still be done.
- A point whose quests are all finished is drawn like one ticked by hand, and hidden with
  "Opened". Its card names its quests, then has the player's note. Their row is under the oculi, not in
  the group "Experience".
- Quests page (`crates/aaru/src/view/quests.rs`): `data/quests.json` has every quest that a player can
  look for, without the hidden ones, the commissions, the weekly requests and the past events.
  Hangouts are left out too: none is in the list of the login. A World Quest that the game places
  nowhere only shows once received: half of these are absent from a very advanced account. So do:
  - those of past events (`over` in `build_quests.py`): named by a table of events or behind a quest
    of an event, named by no table of what stays in the game, and not on the official map. None was
    finished on a very advanced account. Two are named by hand (`PAST`);
  - those of a character that the account does not own (`characters`), all from the tables: Witch's
    Homework and Witch's Revelation, at level 70, Linnea's archive, Sandrone's tea parties. Owned but
    not at the level, the page says which one is needed.
    They have kinds of their own (`Kind`), out of the World Quests, each shown once it has something.
    Witch's Homework and Witch's Revelation also list, greyed and not counted, those of the characters
    that the account does not own;
  When the game gives one quest or another, the one that did not come is not shown.
  The same title twice in a region is one row: the game gives one of them.
- Where a quest starts: its point on the official map, or the first step of the quest in the
  game's data (the mark over it, a place, an object, or a person who does not move). On the 300
  quests that have both, 223 are less than 50 m apart, 36 more than 300 m or in another world:
  past 150 m the point is of a later step, and the game's data wins (`MapView::point_of_start`).
- Whether a quest can be done now (`Quest::status`): only the game knows. The conditions to
  receive one are not in its public data. Received and not finished (`Account::open_quests`):
  "Open", and yellow on the map, or "Waiting" when each of its steps to do now
  (`Account::quest_steps`) only waits for the next day or for another step. A step can also need
  something that the data does not tell: "Open" does not promise that it can be done at once. Otherwise, the quest before it (`before` in `build_quests.py`)
  or the Adventure Rank of its chapter, when they are known. Never say that another one can be done.
  Checked on the order in which one account received its quests: 466 of 472 links. A quest before it
  is known for most Archon and Story Quests, but only for 100 World Quests of 912.
- Primogems of a quest: its own reward in the data, the same as in the game, on game8.co and on the
  wiki for the 9 quests looked at. Not in it: chests, achievements, and the bonus for ending an
  Archon Quest during its version (500 and more).
- "Not open yet", under World Quests: hides the points where the game has opened nothing.
- A quest opened from another page is `Chosen::Quest`: drawn even when the World Quests are off.
- An achievement of `TRIGGER_FINISH_QUEST_*` or `TRIGGER_FINISH_PARENT_QUEST_*` has the numbers of its
  quests (`Achievement::quests`). It may be for one step or one choice: a finished quest does not
  mean that the achievement is done. No button for those of hidden quests and commissions.
- `v1/map/point/info` gives what a player wrote about a point, often nothing: asked when the
  point is chosen. For a chest locked by something unknown, it is the one of the nearest puzzle, 25 m at most, which also says
  what may lock it when the game does not: "Sealed Chest" at 6 m from the one under brambles.
- The same answer has a picture (`img`) for nearly every point: 78 of 80 taken at random on 2027-01-02. It can spoil the
  solution, so the card only has a button, and nothing is asked before the click. Aaru asks the
  site for a smaller one (`x-oss-process`: 100 KB instead of 2 to 9 MB, checked on two of its four
  hosts), only from `*.hoyoverse.com`. It is never written to disk, and let go with its window.
- The puzzles are the group 186 of the site, whose names are asked too, in the player's language.
  The game does not say whether most are solved: the map only shows where they are, and the card
  says so, except for the kinds that are followed (`Puzzle::is_followed`). A challenge
  or a Seelie that the game has shown replaces its point, and follows the switch of its kind
  (`Task::label`), with the same icon.
- Each kind of puzzle has its icon and its switch: 113 of them in Teyvat, the 15 most common always
  in sight. `MapFilters::puzzles` is for all, `puzzles_apart` for those that do the opposite, so a new
  kind follows the others. A kind picked alone shows from afar too, in piles.
- The eye of a category, puzzles or a group of the official map, hides all of it and brings back
  what was chosen: `puzzles_aside`, `points_aside`. A click on a kind in between starts a new choice.
- Yellow is for what the game itself has shown and that is left to take: a number beside its kind,
  "Detected by Aaru" above the list, and a badge on the map from any height (`Mark::is_to_take`). A click
  on a number leaves only them on the map (`MapView::only`), all in the window, without touching the
  settings. The rest comes back with a second click, the label beside the world's name, a switch of
  the list of states, another page, or once they are all taken.
  Those that would cover each other make a pile (`pile_up`): the picture of their kind when they
  share it, else a yellow number alone. A click on a pile zooms in.
- The list of worlds has the yellow number of each other world, on all its floors
  (`left_elsewhere`). Its button only has a tooltip: a dot that stays there would nag. It counts what
  the number that is on counts, which stays on in the world picked if that one has some of it
  (`change_world`). One map for all worlds was left out: their coordinates have nothing in common.
- "Chests not seen in game" (`unseen`) is for the chests and the oculi of the site. Never for its puzzles:
  many had turned it off long before, and their kinds seemed on with nothing on the map.
- While a yellow number is on, a click on a kind, or on the eye of a category, adds all of it, found or not,
  and a second one takes it away (`MapView::more`), without touching the settings. Rows and tiles are
  lit for what was added (`is_shown`). A click on a switch of "Show" brings the rest back.
- The ordinary Seelies have a single model in the game's data, blue, in the desert too. The Electro and
  the warming ones are other objects, and other kinds on the site.
- `crates/aaru/src/view/map.rs` decodes the images in sight, 256 KB each, and paints them itself: not
  through `picture`, as GPUI's elements cannot draw their edge. The same rule applies: 32 MB
  kept (`pictures::too_many`), besides those on display, and nothing once the page is left.

## Floors under the ground

`crates/aaru-core/src/map/floors.rs`, with the page in `crates/aaru/src/view/map/floors.rs`.

- The volumes of the floors are in the game's files (`MultilayerMapRegion`):
  `tools/build_floors.py` writes them to `data/floors.json`. The highest priority wins, then
  the smallest volume. A floor stays 3 m outside its volume, not to blink on the stairs.
- The plans, their names and the numbers of their points come from the site (`point_group`),
  with the switch of the images. Neither the site nor the points give a height.
- `config/floors.toml` says which plan each floor of the game is: 328 of 338, by name for most.
  After a game update, `tools/floors/match.py` prints those that are missing.
- About 40 plans, mostly in Inazuma and tunnels of the desert, have no volume in the game: they
  only show when picked by hand. Enkanomiya and the Chasm have no floors on the site.
- Checked with the teleport points whose height is in the game's files (2026-12-30): 162 of the
  170 on a floor were found on it, and 4 of the 633 others were wrongly put on one. **Not yet
  checked with a real walk.**
- On the page, the points of the other floors are hidden, at the surface too, except from afar
  and without the game. 558 points that the site only flags as underground stay at the surface.
- A step of a route or a quest that is clicked shows its floor, until the player is on it: then the
  map follows them again. One picked in the list stays.
- Two sheets on a disc (`paint_layers`), as in the game: under the ground, blue when its floor is the
  one shown (`Mark::layers`). Points that the site only flags as underground (`icon_sign`), without a
  floor, have none: there is no plan to open.
- The overlay shows the plan behind the radar and the guide, and the floor of what is on another
  one. OBS has the same.

## Names on the map

- `crates/aaru-core/src/map/regions.rs` asks the site for its names (`v1/map/map_anchor/list`), in the player's language:
  the regions of each map, and the places inside, each with the rectangle that it covers. The name goes
  in the middle of it. Never saved. A kind of `area_id` is a nation, which the site does not name: the
  name comes from `zones.toml`, by the name of any of its regions. Only Teyvat has nations.
- `crates/aaru/src/view/map/names.rs` shows the nations below 0.064 pixel for one of the map, the regions up
  to 0.285, then the places. A region that the site does not divide stays with the places.
- A name waits until no wider one is in its way: the zoom from which it has room is worked out once,
  so that nothing comes or goes while the map is dragged. They are drawn over the points, which can
  still be clicked through them.
- `Name::explored` lists the areas of the game that a name stands for: one for a region, all of its
  own for a nation, whose figure is the same mean as on the Exploration page. A place has none: the
  game only counts whole areas (`area_type` 1), so nothing is written under it. The names are matched
  without their capitals and kinds of spaces (`Zones::area`). On 2026-12-31, the 73 areas of the
  game each had one region on the 7 maps, in both languages. One that no longer matches stays without a figure.
- With `true_exploration`, the highest known follows ("109.2 / 112.4%"). That of a nation is the mean
  of its areas', left out when one of them has none or is exceeded by the player.
- They are laid out like in the game: large, without a background, the figure in yellow, at 100% too,
  but without the game's "Exploration Progress:" (the maintainer's choice). In Inter SemiBold, which the maintainer prefers to bold (`crates/aaru/src/view/map/letters.rs`): the
  game's own font is under a commercial licence, and letters that only look like it were refused by
  the maintainer on 2027-01-01. The bar at the bottom left belongs to the window: green once complete.
- What makes them easy to read, compared with a capture of the game on 2026-12-31: their size and
  weight, not an outline. The game shows fewer pins, though, as white as the letters: the teleport
  points under a name are faint (`Scene::paint_named`), and the letters have a soft shadow.
- A name that is shown always has its figure: the room of the others counts it (`Label::apart`,
  `FIGURE_WIDTH`). Names come and go in time (`Turn`), never along the zoom: it can stop anywhere.
- In a small world, the farthest zoom is already past 0.285: the region stays there up to 1.3 times the
  farthest zoom (`FROM_AFAR`), or its figure would never be seen.
- The names have no switch since 0.1.6: one that was turned off before is ignored. Without the game,
  the corner at the bottom left shows the mean of the areas of the map on display.

## Points ticked on the official map

- `crates/aaru-core/src/map/ticks.rs` reads what the player pastes: the page `v1/map/point/mark_map_point_list` of a map,
  which answers the account that the browser is signed in as. The player opens it, copies it and
  pastes it in the window of `crates/aaru/src/view/map/import.rs`. Aaru never asks for it, and has neither
  the password nor the cookies: do not change that. HoYoLAB is signed in to from the page of the map.
- Asked signed out, it answers `retcode` -2004. An empty list does not say which map it is for.
- Its `point_id` is the `id` of the points of the site: checked on a real list of 4,602 points of
  Teyvat, 2026-12-30, all known. `fresh_end_time` was in 2042 for all of them: not read.
- Kept per account in `ticks.json`, number and kind of each point. Pasting a map again replaces it.
  Those of Teyvat.me's map are added to them: see [teyvat.md](teyvat.md).
  Teleport points are left out: the game tells which ones the player has.
- A ticked point shows as opened, only where the game has shown nothing: a chest that the game
  sends takes the place of its point (`Map::unseen`). A point that is not ticked proves nothing.

## Probably opened

- For what the game sends as long as it is not taken. The site rates how hard most points are to get
  (`Difficulty`), and `Spot::always_there` relies on it. At the surface, on chests up to 5.0:
  - Mora chests: all;
  - common and exquisite chests: the easy ones (291 of 294 were there from the start), never the
    hard ones, and the others (old points have no rating) when no puzzle is within 25 m (720 of
    762);
  - oculi: only the easy ones. In players' notes on 89 of them, 4 easy ones of 53 speak of a
    puzzle, a quest or a barrier, 13 medium ones of 26, 9 hard ones of 10;
  - precious, luxurious and remarkable chests: never. 51 to 83% were there from the start, and too
    few are rated to tell better.
- The attribute 3 of the chests ("How to Obtain") only has one value, 62, on old points: no use.
- The site gives 2 to 4% of the chests another kind than the game: a point beside a chest still to
  take is left alone.
- `State::LikelyOpened` is for display: never save it, an older Aaru could not read the file.
- `World::settled` gives the player once they have been followed for 5 s without a teleport nor a
  silence. `crates/aaru-core/src/map/passed.rs` then keeps their cell of 20 m, in `passed.json` for each account: under the
  same switch as the trail, and erased with it.
- A point of the official map that the game has not shown, 3 cells at most from one of these, is
  probably opened. The game sends up to 4: one is left for points placed by hand. The player
  must have been on the floor of the point (`Spot::floor`), or at the surface for a point of the surface:
  the effect of the height is not known. 0.1.5 did not keep the floor: its cells only count for the
  surface.
- On the floors, up to 5.0: 75 of 99 Mora chests were there from the start (429 of 482 at the
  surface), and 62 of 68 of the common and exquisite ones that count.
- Every point of these kinds can be reached on the seven maps (2026-12-31), but 44 of Teyvat on
  18 plans that the game gives no volume for, mostly tunnels in the desert and Inazuma: never
  probably opened.
- A chest or an oculus already sent, still to take, but absent for a player who is near,
  80 m above or below at most, is `missing`.
- The game has the last word: sent again, the chest is to take. Turning the opened chests off or on
  does the same to these; their own switch shows them alone.

## Points marked as found

- A button on the card of a chest, an oculus, a puzzle, a challenge or a Seelie. The other points of
  the official map have none: most of them grow back.
- A point that the game has not shown goes in `found.json` (`crates/aaru-core/src/map/found.rs`), apart from `ticks.json`:
  pasting a list again would erase it.
- What the game has shown keeps its state from before in `marked`, to take it back. The game has
  the last word: sent again, a chest is to take again.

## Enemies beaten

- `crates/aaru-core/src/map/camps.rs` keeps them in `camps.json` of the account, by camp (the group of the game), until
  they should be back. Their points on the official map are gray with a check meanwhile, and the players' routes leave
  them out. Only once nobody of the camp is left in sight.
- When they are back goes by camp, not by enemy. Compared with public scripts of the game 5.0 (`refresh_id` of
  each group): of 219 camps with an elite (a Mitachurl, a Ruin machine...), 199 come back at 4:00 on
  the server and none after 12 hours; of 905 small ones, 803 come back after 12 hours. The camps of a kind
  newer than that take the first of both. An enemy that the game sends again is back at once. **Not measured in
  game**: when the 12 hours start is a guess, the first one beaten.
- A beaten enemy goes with the nearest point of its kind, 30 m at most, one each (`pair`). In the same scripts,
  three enemies in four have one within 20 m. The others mark nothing.
- The kinds of the site and the numbers of the game are linked by `KINDS`. A new kind must be added there.
  The bosses are left out: they come back within minutes.

## The Unusual Hilichurl

- `crates/aaru-core/src/map/wanderer.rs`, kept in `wanderer.json` of the account. Its 14 places are the points of the kind
  87 of the official map. In the public scripts of the game 5.0, they are one group with a single enemy: seen
  at one place, it is at none of the others. **Not measured in game.**
- It leaves for another place, never the same one twice in a row, every 12 hours (`refresh_id` 1001), or when it is
  beaten if the last time was 12 hours before or more. When the 12 hours start is not known: what Aaru saw is
  forgotten 12 hours later, and it may have left before.
- A place is empty once the player has been within 3 cells of it, as for `passed.rs`, without the game sending it. That
  it is sent as far as the small objects is a guess. Needs the trail turned on, and is erased with it.

## Not done

Chests opened and oculi taken before Aaru, unless ticked on the official map or probably opened; which chest a puzzle gives.
Not checked: position on a boat, on a saurian or while swimming; co-op.
