# Farming routes

Asked by Antoine on 2026-12-29. A route is a list of steps: a teleport point, then what to
gather from there, in order.

- `src/routes.rs` asks and makes them, `src/guide.rs` follows the player along one,
  `app/src/view/map/routes.rs` is the "Routes" tab of the Map page, and
  `app/src/overlay/guide.rs` the panel over the game, at the place of the radar.
- The site recommends 55 (`get_recommend_path`, then `get_share_map_spots`, which wants
  `map_id` as a string): Teyvat's specialties only, without the last ones, and without part of
  the points (118 of the 175 Qingxin). The titles are poor translations: the page uses the name
  of the kind of points.
- Aaru makes its own from all the points: groups of those less than 130 m apart, the closest of
  the nearest teleport points, the nearest stop each time, then 2-opt. A step is cut where a
  teleport is shorter, counted as 60 m of walk. The most worthwhile steps come first, 60 at
  most. On the 50 routes compared on 2026-12-29, for the same number of points it is about as
  long as the official one. Lengths are straight lines: cliffs are not known.
  The dark lines of the map do not tell them: over 413 pairs of teleport points of Mondstadt and
  Liyue, 40 to 500 m apart, the number of lines between two has next to nothing to do with their
  difference in height (correlation of 0.1), on 2026-12-29.
- `src/water.rs` tells the water of Teyvat by its colour on the site's images of the background
  (288 of 256 pixels, 8 m each, 2 MB). A walk with more than 60 m of water in one go counts as
  very long, so another start or order replaces it. Over all 166 kinds of points, legs across
  more than 60 m of water went from 199 to 11, the last ones towards islands. Snow,
  the tundra and frozen lakes are told apart; one forest is not, and has an exception. What is
  in the water itself is left alone, as in Fontaine. The other maps have the same colours
  without water: nothing is read there.
- The player chooses between both when both exist, the official one first.

## Floors and heights

- The site gives the floor of a point (`floor_id`, named by `point_group`), never its height. A
  step stays on one floor. Mondstadt to Sumeru have nearly no floors on the site.
- The height shown is the game's own: it announces what grows about 100 m away
  (`World::gathers`), with its exact place, which replaces the site's.

## Teleport points

- `tools/build_teleports.py` makes `data/teleports.json` from the game's `scene<N>_point.json`:
  waypoints, statues, domains, with the number that the game uses.
- The site's points are matched to them: same kind, 35 m at most (the farthest is
  at 28 m). Two of about 1,000 match nothing, 106213 in Snezhnaya and 96380: they are never
  used as a start. The first one was, for an account with nothing there.
- `unlocked` (5429) lists those that the account has, for each scene, at login. `newly_unlocked`
  (8687) comes when some are unlocked. Checked on recordings of two accounts, 942 points and
  7. Saved with the account.
- A route only starts from points that the player has. The padlock says that a closer one is
  locked. What is more than 1,000 m away from all of them, with a locked one closer, comes
  last, and the guide leaves it out: `Step::is_locked`. The list of materials puts those
  with nothing else at the end of their group. Before the first login with this version, all of them count as unlocked, and
  the page says so.

## What counts as gathered

- `disappear` with reason 6 names what was picked up: 18 of 18 plants and foods on recordings.
  The bag changes at the same moment. Either one is enough, and both together count once.
- No recording has an ore being mined: the bag should tell. Neither that nor a Qingxin was
  seen on a recording.
- Going within 10 m of a stop, then 25 m away without gathering: it was not there, and the
  guide goes on. For what has no known item (group 60 and wood), that counts as gathered.
- The disc shows more or less around the player with the distance of the next stop, with the
  zoom of the chests' radar in the last 40 m.
- Nothing is saved: a route starts again when Aaru is opened.
