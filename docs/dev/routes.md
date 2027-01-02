# Farming routes

Asked by the maintainer on 2026-12-29. A route is a list of steps: a teleport point, then what to
gather from there, in order.

- `crates/aaru-core/src/map/routes.rs` asks and makes them, `crates/aaru-core/src/map/guide.rs` follows the player along one,
  `crates/aaru/src/view/map/routes.rs` is the "Routes" tab of the Map page, and
  `crates/aaru/src/overlay/guide.rs` the panel over the game, at the place of the radar.
- The site recommends 55 (`get_recommend_path`, then `get_share_map_spots`, which wants
  `map_id` as a string): Teyvat's specialties only, without the last ones, and without part of
  the points (118 of the 175 Qingxin). The titles are poor translations: the page uses the name
  of the kind of points.
- Aaru makes its own from all the points: groups of those less than 130 m apart, the closest of
  the nearest teleport points, the nearest stop each time, then 2-opt. A step is cut where a
  teleport is shorter, counted as 60 m of walk. The most worthwhile steps come first, 60 at
  most. Two steps become one when walking between them is shorter than teleporting again
  (`join`): Valberry went from 8 steps to 6, and 2,492 m to 2,267. On the 50 routes compared on 2026-12-29, for the same number of points it is about as
  long as the official one. Lengths are straight lines: cliffs are not known.
  The dark lines of the map do not tell them: over 413 pairs of teleport points of Mondstadt and
  Liyue, 40 to 500 m apart, the number of lines between two has next to nothing to do with their
  difference in height (correlation of 0.1), on 2026-12-29.
- `crates/aaru-core/src/map/water.rs` tells the water of Teyvat by its colour on the site's images of the background
  (288 of 256 pixels, 8 m each, 2 MB). A walk with more than 60 m of water in one go counts as
  very long, so another start or order replaces it. Over all 166 kinds of points, legs across
  more than 60 m of water went from 199 to 11, the last ones towards islands. Snow,
  the tundra and frozen lakes are told apart; one forest is not, and has an exception. What is
  in the water itself is left alone, as in Fontaine. The other maps have the same colours
  without water: nothing is read there.
- The player chooses between both when both exist, the official one first.

## Floors and heights

- The site gives the floor of a point (`floor_id`, named by `point_group`), never its height. A
  step stays on one floor. Qiqi's Notebook has other numbers for its floors, not matched: for a
  player's step, the page shows the floor of its teleport point. Mondstadt to Sumeru have nearly no floors on the site.
- The height shown is the game's own: it announces what grows about 100 m away
  (`World::gathers`), with its exact place, which replaces the site's.

## Teleport points

- `tools/build_teleports.py` makes `data/teleports.json` from the game's `scene<N>_point.json`:
  waypoints, statues, domains, special points, with the number that the game uses.
- Their icons are the official map's (`Kind::image`), downloaded like the others.
- The site's points are matched to them: same kind, 35 m at most (the farthest is
  at 28 m). Four are drawn farther, `DRAWN_ELSEWHERE`: under the ice of Snezhnaya, the site moves
  everything by the same 430 m. All of them match a point of the game.
- Routes start from the special points too, once unlocked, except those shut in or up in the air
  (`SHUT_IN`), and the map tells more about them in `map.md`.
- `unlocked` (5429) lists those that the account has, for each scene, at login. `newly_unlocked`
  (8687) comes when some are unlocked. Checked on recordings of two accounts, 942 points and
  7. Saved with the account.
- A route only starts from points that the player has. The padlock says that a closer one is
  locked: the map shows it in gray, with a dashed line to the first stop. What is more than 600 m
  away from all of them, with a locked one closer, comes last, and the guide leaves it out:
  `Step::is_locked`. A field counts from its closest edge, so that it is not cut in two: Wolfhook
  starts at 519 m for an account with only Mondstadt's first points. With all the points, 95 % of the steps
  of each of the 18 kinds measured start within 450 m. The list of materials puts those with
  nothing else at the end of their group. Before the first login with this version, all of them
  count as unlocked, and the page says so.

- On the Map page, a full line is walked, and a dotted one goes from the last stop of a step to the
  teleport point of the next: `paint_dots`.

## What counts as gathered

- `disappear` with reason 6 names what was picked up: 18 of 18 plants and foods on recordings.
  The bag changes at the same moment. Either one is enough, and both together count once.
- An ore: the bag tells, seen in game by the maintainer on 2026-12-29. No recording has one being
  mined, nor a Qingxin.
- Going within 10 m of a stop, then 25 m away without gathering: it was not there, and the
  guide goes on. For what has no known item (group 60 and wood), that counts as gathered.
- The disc shows more or less around the player with the distance of the next stop, with the
  zoom of the chests' radar in the last 40 m.
- The game announces what grows in a square around the player: always within 80 m on both axes,
  never beyond 100 m (4,352 announcements on 13 recordings). So a stop of any step within 70 m on
  both axes, with nothing announced, is empty: after 1.5 s, or 5 s after a teleport. The guide
  goes past all of them at once and says how many (`Guide::look_around`); if one is announced
  later, it comes back. Only for the items known to be announced
  (`Harvest::is_announced`), and never for Withering Purpurbloom.
- `crates/aaru-core/src/map/harvest.rs` keeps what is gathered or mined, even without a route, in `gathered.json` of
  the account. A route leaves it out until it grows back. Without a route, an ore counts when it
  goes away beside the player, then the bag gets more of it: not tried in game.
- It grows back after 24 hours (iron), 48 or 72 (other ores), 46 (specialties), then it is erased with
  the next save. What the game announces always wins over these times. They come from the
  [wiki](https://genshin-impact.fandom.com/wiki/Respawn), and from its
  [page on specialties](https://genshin-impact.fandom.com/wiki/Local_Specialty) for the 46. Since 2.0,
  players [report](https://www.hoyolab.com/article/709626) that ores come back at midnight of the
  server: some can be there before Aaru says so.
- What was gathered before the route, or is empty, stays in gray with a check, on the disc and on
  the page. It counts in the total. What is gathered along the route is green.
- A route left before its end is kept in `routes.json` of the account (`crates/aaru-core/src/map/unfinished.rs`):
  what is over at each stop, and the next one, saved on each change (`Model::keep_route`). By stop and
  not by step: a teleport point unlocked meanwhile cuts the route in other steps. The last 30 are kept, one for each
  route; one that is over is forgotten. The guide always goes on from there; "Start over" forgets it, but what
  has not grown back stays left out. The Routes tab proposes the last one left, above both lists, and
  starts its guide with "Resume". Without the game or the overlay, it only opens the route.
- The choice between the official routes and the complete ones is saved too
  (`MapFilters::complete_routes`): one for all materials. A
  material without an official route shows the complete one, and leaves the choice as it is.
- Favorites are in the settings: kinds of points (`MapFilters::favorite_labels`), and players' routes with
  what their row shows (`favorite_routes`). Nothing is sent to the site's own count of favorites.

## Routes made by players

Read live from [Qiqi's Notebook](https://qiqis-notebook.com): a new route needs no new Aaru. Cotton, of
its team, agreed on Discord on 2026-12-30 ("we are a public resource"). They were promised a credit with a
link back, and a proper user agent: `web::FAN_SITES` get `Aaru/<version> (+<repository>)`.

- `crates/aaru-core/src/map/notebook.rs` asks and converts, `crates/aaru/src/view/map/players.rs` shows. Their API is not documented:
  what follows was seen on 2026-12-29 and can change.
- `/v1/gateway/routes`: 20 a page, the last changed first, `sort=Views`, `verified=true`. Their host keeps the
  answers close: the same addresses as their own site must be asked. `/v1/api/routes?query=`: the search, in the titles only,
  which reaches their server each time.
- To weigh little on it (a rule): the next page is only asked near the end of the list, a search
  half a second after the last letter and with three letters at least, a list is asked again after 10 minutes,
  a route when it changed or after a day. All the points (1 MB compressed) are kept in
  `notebook/points.json`, and asked again after a week, or a day when a route has an unknown one, with
  `If-None-Match`: 304 and nothing else if they are the same. After a 429 or a 5xx, nothing is asked for five
  minutes. Never call their counter of views (`POST /v1/api/metrics/route`) without asking them.
- "For your goals": `Notebook::best` asks for the routes with a kind of points (`values=`, several mean
  all of them), and keeps the most viewed one with at least half of its kinds for that material, at most two
  requests each and 12 materials. Enemies are linked to what they drop by the Adventurer's Handbook
  (`data/drops.json`). Over the 1,276 routes of 2026-12-30: the chosen titles all match their material, 2 groups of
  materials missed out of 162 that have a route. Materials of bosses are left out.
- A route is an ordered list of points: numbers of theirs, or points that the author put, with a name.
  A teleport point starts a step (`notebook::Route`). The author's order is kept, unlike the site's
  routes: a step whose teleport point is locked starts from the nearest one that the player has, or
  is left out by the guide (`Atlas::follow`).
- Their coordinates are the game's, moved: `LAYERS`, fitted on teleport points. Medians of 1 to 4 m; against
  the official map's plants and ores, 5 m, and 97 % within 25 m. `z` is the number of an underground map, not a height.
- `quantity`: one point is often several things. `guide::Target` says what a stop is: so many of an item
  (`Need::Gather`), so many enemies (`Beat`), so many things that nothing tells (`Pass`, over when the player
  goes on), or a place to go through (`Reach`, the author's own points: over within 10 m, or
  once a later stop of the step is).
- An enemy counts when its HP reach 0, at the closest stop of its kind within 40 m of where it came into
  sight (`Guide::fight`). Kinds are told apart by their icon. The stop is also over 3 s after the last one around dies,
  even if the route says more. If none was there, going within 10 m then away ends it, like `Pass`. Before,
  that was the only way: beaten from farther, a camp was never over. Tried in game by the maintainer on
  2026-12-31.
- Names and pictures are the game's own, found by the English name: every plant and ore, and
  the 289 kinds of enemies of 2026-12-31, nine of them through `OTHER_NAMES`. A new one that is not found is over when the
  player goes on.
- A route across several worlds shows the one with the most stops, and says how many steps are elsewhere.
