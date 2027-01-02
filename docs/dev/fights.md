# Fights

How long a fight lasts, when it ends, what counts, and how past fights are kept.

## Duration of a fight

- From the first to the last hit dealt, and the interface says so beside the DPS
  (`Text::counted`). Decided on 2026-12-28.
- The Miliastra Wonderland's DPS test shows a lower DPS for the same damage: its timer
  starts before the first hit (75.25 s against 74.07 s in one test).
  `Settings::wonderland_timer` follows that timer instead. Off by default up to 0.1.1,
  on since: its new name in `settings.toml`, `stage_timer`, turns it on for everyone.
  The history keeps both figures. The export, the WebSocket and gcsim ignore it.
- Replayed on that test with a separate script following the same rules: 23,306,143
  damage in 75.253 s, against 23,305,979 in the game, which rounds each hit down.
- A hit on an enemy already dead comes back with `[hit] refused` as its serial, and is
  taken out of the fight. Read 6 times in the same capture. Counting them twice, as
  before, put the total 50,284 above the HP lost; without them, 72.
- Stages are made by players, so this only works in those listed in `[stage] dps_tests`
  (`protocol.toml`). To add a stage, its ID is at the bottom right of the game, beside the
  UID; check its timer in a capture first.
- The name and the cover of a stage are asked to HoYoLAB (`map/stages.rs`, tried on 2026-12-31):
  searched in four recordings, the game only sends the number. The address of a cover holds a key
  that lasts about a day, so it is asked again each time the player enters.
- The timer's key changes when the author updates the stage: 24801105423 went from 119 to
  122 between 2026-12-27 and 2026-12-31, and the DPS was silently back to the hits. So any
  timer of the stage itself (`owner`) that starts is taken, then only its own stop. Right
  for the 4 starts recorded; the other timers of these stages only stop, on entering, or
  belong to another owner.
- 24801105423: the player starts the timer, and its stop gives the time elapsed.
- 29090551272 (`on_hit`), read in one recorded test on 2026-12-28: the first hit starts
  the timer and counts, though the start arrives 31 ms after the server's copy of it.
  So the start takes that hit out of the fight going on. In a second one, the start came
  1.5 s before the first hit: something else starts it too. The player stops it, and the
  stop has no time elapsed: Aaru takes the time between the two messages, 16.308 s
  against 16.32 s in the game. The exact figure is in a stage variable (command 178,
  key 10), not read. The start comes twice; a stop also comes on entering the stage.
  Never seen: hits between two tests, a second start, more than 60 s (field 2 of the
  timer is 60, perhaps a limit).
- While the timer runs, the time goes on without any hit and the DPS goes down, as in
  the game, and the fight does not end (`Combat::settle`).
- A login straight into a stage has neither `[wonderland]` nor `[stage]`: only the
  loading message (`[loading]`) gives the stage. Seen with its ID on 3 entries out of 3,
  and never elsewhere in 13 others.
- When the player logs back in straight into a stage, the game groups the login
  messages in `[union]` batches: `Protocol::open` reads them, except for the location,
  since the Wonderland's own scenes come in batches too (6 entries out of 6, never at
  top level) and would hide it. Such a login was read well in the game on 2026-12-28.
  `listen --packets` withholds the batch that holds the characters too.
- The start of the timer opens a new fight, whatever the setting. When it stops, the
  game's figure only has the hits the server had confirmed by then
  (`Stop::last_hit`).
- Seen in one capture (2026-12-27) with one whole test. Never seen: a pause, which may
  use state 2. If Aaru starts while the player is already in the stage, it stays
  unknown until they enter it again.
- `[stage]` also holds the player's ID, name and signature: never log it whole.

## When a fight ends

- The game sends the list of enemies fighting the player about every second
  (`[engaged]`), then once an empty list when the last one dies or gives up. The
  fight is over 5 s after that empty list, because it sometimes comes mid-fight.
- A domain says itself that it is over (`[domain_end]`): the fight ends 1 s later, the time
  for the last HP to come, and the last hits: two were seen 48 and 170 ms after it. Seen on
  2027-01-01 once in each of six fights of a recording, 18 to 50 ms after the last hit, and on
  2026-12-27 six times in another; artifact domains and the Stygian Onslaught are not told
  apart there. Tried in game in domains. Never in the Miliastra Wonderland, nor in the
  Abyss (2027-01-02, floor 12). Its content describes the player: never log it.
- No loading screen parts the halves of an Abyss chamber. The second team is told 2 to 5 ms
  after the last hit of the first half, about 1 s before the empty list, and 6 to 18 s before
  its own first hit. Hits of the first team still came 166 ms after it. So the first fight
  ends for good 1 s after the new team, if someone who fought in it has left
  (`Combat::left_abyss_half`). Seen on 2027-01-02 in four changes of half on floor 12; the 5 s
  after the empty list were not enough in one of them, by 3 ms.
- While enemies are listed, up to 60 s without a hit stay in the same fight.
- The list stops during a pause or a victory screen (command 830, field 9 = 1),
  and the empty one then comes about 10 s late: if every enemy hit is dead, the
  fight is over 5 s after the last list. A restart can skip the empty list.
- The time spent in a menu or in the pause is left out of the length of a fight, so of its
  DPS (`crates/aaru-core/src/combat/pauses.rs`, agreed by the maintainer on 2026-12-29 as long as it is sure). A
  pause only counts once it closes, and if enemies were listed just before it, then not for
  2 s. An enemy listed, a hit or a skill more than 0.5 s after it opened cancels it: other
  players are there, or its end was missed. In doubt, real time counts, so the DPS is never
  inflated. Between two waves, or where the game lists no enemy, it stays real time too.
- `Fight::pauses` keeps them and every other time stays real, so the fights saved before do
  not change. `Fight::played` cuts them out for the page of the fight, gcsim and
  genshin-fight. Totals go through `Tally::seconds`. The rule of the 60 s without a hit
  still counts them: a longer pause cuts the fight in two.
- Without any list, the old rule applies: 10 s without a hit. A loading screen
  always ends the fight. All of it is in `Combat::settle`.
- A fight that is over resumes, up to 60 s after its last hit, if the same enemy
  comes back alive (listed or hit). In the Abyss, any enemy in the same chamber
  with the same team is the next wave, without a time limit; in the Theater,
  within 60 s, because its acts cannot be told apart. A loading screen or another
  place ends it for good (`Combat::resume`). A resumed fight is written again in
  `history.jsonl`, and the last line counts.
- It does not resume if the team changed since the enemies left, which the game only
  allows out of combat, or if the enemy went back to full HP once no longer listed:
  the player fled. Healing while an enemy is listed changes nothing (seen in the
  Wonderland).
- Damage left behind can land after a teleport to a nearby waypoint: the loading
  screen ends the fight, then these hits open a small one, from 100 m away (seen on
  a Radiant Moongecko, 10 hits in 10 s).
- The client also sends 589 (7 = enemy, 14 = 7) when an enemy gives up, then 4972
  (14 = enemy) when it is home, just before it heals. Not used: the list and the HP
  are enough. Shizuka's definitions have no message for the start or end of a fight.
- Waves of the Abyss and Theater were only tested on rebuilt messages.
- `analyze --ends all` shows when each recorded fight is declared over. That the
  list follows the combat music is a guess: captures do not tell.

## FPS and ping

- `[heartbeat]` (sent by the game every 5 s) and `[pings]` (received every second), kept with
  the fight each time they change, and averaged over its length in the title of its page.
- Read on two recordings of 7.3, on 2027-01-01. The ping was 12 to 18 ms in one of them;
  alone, the list has one player. With others it names them by UID only, so nothing is kept:
  the fight does not know the player's.
- Never seen: more than 60 FPS. Whether the game tells the real figure with an FPS unlocker
  is not known, so nothing may be said of one yet.

## What does not count

- Hits on objects, and on ordinary animals: birds, squirrels, fish and pets, but also those
  that bite, such as boars, wolves, tigers and Rock Crabs. They open no fight, and change
  nothing in the one going on. Asked by the maintainer on 2026-12-29.
- `harmless` in `data/gear.json` lists them: the animals of the game's archive whose base
  attack is 0.51, the value given to those without any attack, or with less than 100 base
  HP and no battle music. The game's type `MONSTER_ENV_ANIMAL` leaves out most of them.
- Still counted: the Great Snowboar King, the Ancient Ironquill, the few animals with many
  HP made for challenges, and anything that is not an animal, even if it never hits back:
  the targets of DPS tests.
- Fights recorded before that, against these animals only, are hidden by `Model::kept`
  unless pinned. Nothing is erased: `history.jsonl` and their details stay.
- An animal that appeared before Aaru started is unknown, so it counts.

## Where everyone was

- Asked by the maintainer on 2027-01-01, for the bonuses that depend on the distance (Aqua Simulacra)
  and to make a shared fight harder to invent. In `Fight::positions` and `Hit::impact`.
- Measured on 4,322 hits of seven recordings: none lacks its point of impact, nor a position of
  the target and of the character played. At the hit, the last one told is 0.3 to 0.5 s old for the
  character, 1 s at most, and 0.4 to 2.4 s for an enemy, at times over 5 s: it is only sent when it
  moves.
- Going in a straight line to the next one changes the place by 10 to 25 cm in most recordings, and by
  0.6 to 3 m for one hit in ten, up to 17 m for an enemy that jumps. It changes the side of an 8 m limit
  for 73 hits. So the file has what was told, with its time, and the reader works out the rest.
- Replayed on four recordings (22 fights, 523 s): the exports are the same as before, apart from these
  two. They add 11 to 13% to a file, 48% where many enemies move, or about 3 KB compressed for
  each minute.
- Characters off the field send nothing: their entity stays where it left.
- A position told while the fight is thought to be over is lost, but the last one comes back with
  the next hit.

## Past fights

- `history.jsonl` has one line of totals per fight, never deleted: records and the
  menu are made from it. `fights/<time of the first hit>.json.gz` is the whole fight,
  read only when it is opened. `Settings::keep_fights` (90 days; 0: forever) deletes
  these files when Aaru starts, not when the setting is changed: a wrong click can
  be undone. Up to 0.1.4 the default was 30 days, saved as such: a saved 30 becomes 90,
  unless `keep_fights_chosen` says that it was picked since.
- A week before the first details go, a line on the overview says so
  (`crates/aaru/src/view/reminders.rs`), less when they are kept less than a month. Pinned, deleted and
  hidden fights do not count, nor those that only have their totals. Once closed, it comes back
  when another length is chosen.
- The file is `combat::Fight` as it is, not the open format: that one leaves out what
  the page needs. A new field in `Fight` needs nothing. One in `Hit`, `Cast`, `Entity`
  or `Distance` needs `#[serde(default)]`, and no variant may be renamed: the test
  `a_saved_fight_stays_readable` fails otherwise. Never change its
  sample.
- A fight without a file (older, deleted) opens on its totals.
- Cost on a made-up fight of 3 minutes and 3,600 hits: 160 KB, 5 ms to write and 4 ms
  to read on Linux. Written every 5 s at most, without holding the model.
- `crates/aaru/src/view/fights.rs` lists them all, with filters. A fight without a mode falls
  under "Open world and others": also domains, and fights from before the mode was noted.
- `Settings::listing` chooses the fights that are listed, by length, place and enemy: asked by
  testers whose resets and small enemies filled the list. The others are hidden, never
  erased, and the page has them under "Hidden". Nothing is hidden by default. A fight
  goes by its enemies only if all of them are hidden, and one enemy that always shows is enough
  to list it. The length is the one
  the lists show, so it depends on `Settings::count`. Pinned fights and the one going on
  always show. The choice is in the settings and in a window of that page
  (`crates/aaru/src/view/listing.rs`), and every list follows it: use `Model::listed`. Records, bests and
  the number of attempts still count hidden fights.
- `marks.json` tells which fights are pinned or deleted. Pinned: never cleaned up. If
  the file cannot be read, nothing is cleaned up at all.
- Deleting only marks the fight: it leaves every list, record and best, and can be
  restored for 30 days. After that its details are erased at launch, but its line stays
  in `history.jsonl`, which is never rewritten. Use `Model::listed` for a list,
  `Model::kept` or `Model::recent` for a figure, never `history`. A deleted fight that goes on
  comes back.
- An old fight is exported to gcsim with the gear it was played with.

## Timeline

`crates/aaru/src/view/timeline.rs` puts everything on one axis (`buffs::Axis`): the DPS curves
(`curves.rs`), who was on the field, energy and HP (`gauges.rs`), and the buffs.

- What came just before the first hit shows too, on a lighter background and with negative
  times: `Fight::opening`, 8 s at most (`OPENING_MS`), from the first action, or from
  the first buff that the team gave and that still counts for that hit. A change of character
  alone left an empty space (a tester, 2027-01-02). It is only for display: the time and the DPS still start on the first hit.
  Asked by a tester on 2026-12-29, who swaps from Sucrose to Mavuika to
  pass on the buff of Thrilling Tales of Dragon Slayers.
- `Combat::played` remembers who was played while no fight goes on. The fight gets it when it
  opens, and when it resumes, as between two waves of the Abyss. The last actions of the
  overlay use the same stays: a character who did nothing shows with their name alone.
- The team's curve, and one per character once ticked: kept from a fight to the next while
  Aaru is open, not saved. One curve always stays.
- The curve is already the damage of each second, not an average since the start. Above a
  minute shown, a point covers several seconds and gives their average.
- "Hits", beside the title, draws each hit in the place of the curves (`strikes.rs`): a
  line as high as its damage, for players who want the numbers themselves (a tester's
  request, 2026-12-29). Off by default, not saved. The boxes stay the same: with the
  team's ticked, a character once ticked stands out and the others fade. Everything is then
  placed to 20 ms (`Axis::exact`) rather than from the middle of a slice.
- Colours are those of the elements, as for the buffs; a second character of the same
  element gets a lighter shade.
- Damage that belongs to nobody is only in the team's curve.
- Who was on the field, and what they did there, comes from `gcsim::stays`. Fights saved
  before `Fight::field` only have the actions to tell.
- A gauge is brighter while the burst can be used. That is a full gauge for energy, but
  `Special::needed` for Skirk (50 out of 100) and Mavuika (100 out of 200). Q marks what
  `Cause::Burst` took: Skirk's other burst is free, and takes nothing.
- No gauge for the fights saved before `Fight::vitals`, and no empty section either.
- "Reactions" (`reactions.rs`) has one line per character, with a mark for each reaction
  triggered, in its colour. In the list of hits, a reaction is named after the target of the
  hit that triggered it, and its damage has its name in the place of "Other",
  also in the breakdown of each character (`Fight::shares_of`), not in the kept totals.
- "Elements on the enemy" (`auras.rs`) draws `Fight::auras`: one enemy at a time, at first the
  one that took the most damage. Between two changes the line goes down at the rate told by the
  game. It stops with the last thing known of the enemy, a hit or an element: a dead one is not
  told. All the lines have the same scale, so their heights compare.
- Under the mouse, "0.80 → 0.40 U" is just before, then after. With "Hits", that is what the hit
  took: both have the same time in the recordings. No time left for Frozen, which thaws faster
  and faster, nor while hits stop the element.
- Energy lost to a gauge already full is given in particles, not in points: the game says
  nothing of what it was worth, nor of what a gauge nearly full could not take.
- What the mouse points at is lit through the whole timeline, from its start to its end,
  and the box beside it tells about nothing else: a dashed line did not
  say where the second stopped. With the curves it is a slice, one second long up
  to a minute shown. With the hits it is the nearest one, or those closer than a 400th of
  what is shown (about 3 pixels): zooming takes them apart. A hit alone also has the sum of
  the buffs behind it. Its number in the string ("N3") is only given when `Fight::casts` has
  one at the very same time.
- A click on a hit opens it over the page, with the lines and the buffs of the list below
  (`Stats::hit_window`): that list may be far, and stops after a while. Hits too close to be
  told apart open together, the biggest unfolded. A drag of the zoomed timeline opens nothing,
  nor does a click below the chart: the layer that follows the mouse covers the buttons there.
- On the timeline, a buff has one line and its text never leaves the room it has (`Room`): the
  effects are cut first, and the name only when it has no room itself. Everything is under the
  mouse (`Hint`), with the image of the set, weapon or talent: no second icon in the line, the
  faces are small enough.
- In the list of buffs of a hit, the name is never cut and the effects are always below it,
  everything on the left. A line never ends inside an effect. In the sums,
  `?` marks a stat for which one amount is unknown (`Text::buff_total`): "CRIT DMG" alone
  looked like a line cut short.
- Zoom (`zoom.rs`): Ctrl + wheel around the mouse, down to 10 s, then Shift + wheel or
  dragging to move. The wheel alone still scrolls the page. The curves and every line
  below share the `Axis`, so they zoom together, and a minute or less shown is cut into
  slices of one second whatever the length of the fight. `Axis::place` brings back to the
  edges what is outside: check `Axis::shows` before drawing anything that has a time.
  The zoom belongs to one fight and is not saved. The range beside the title is a button:
  a slider for both ends and ready-made lengths, for those without a wheel.
- Several changes on the same pixel are drawn as one (`gauges::steps_seen`): Furina alone
  changes the HP of the team several times per second.
- Everything runs to `Fight::dealt`, the last hit on an enemy or on its shield. With
  `Fight::hits` alone, the actions and buffs of a Stygian fight of 32 s stopped at 4 s: the
  boss's shield had taken the rest.
- To look at it without a capture: write a made-up `Fight` with `fight_store::save` and its
  `Summary` with `history::append`, in `Aaru\data\accounts` under a temporary `LOCALAPPDATA`, and
  start Aaru with it and a temporary `APPDATA`. Outside Windows: in
  `.local/share/Aaru/accounts` under a temporary `HOME`, with `APPDATA`, `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` unset. With only some of them, the
  real data can move into the temporary folder: read the warning under "First launch" in
  [interface.md](interface.md) before deleting it.

## Shields of enemies

- A hit on an enemy's shield takes no HP: `damage` is missing, and `[hit] absorbed`
  holds the amount. `Fight::absorbed` keeps these hits apart, and they keep the fight
  going.
- The server's copy of a hit without `damage` nor `absorbed` took nothing: the HP are locked.
  An Abyss Lector (2026-12-30) stays at 15% while its shield goes up, and 19 hits of the
  player's game, 1.3 million damage, came back empty. They are forgotten. The hit that reaches
  the lock is not cut by the server: it still counts whole.
  After such an answer, the next hits on that enemy wait for theirs before they count, or the
  DPS would blink at each hit (`combat/locked.rs`).
- Other locks keep the damage in the server's copy, as Maguu Kenki changing phase at 70%
  (2026-12-30, 13 hits). Nothing in the hit tells it. The sign is that no HP message (6587,
  1010) comes with the copy: `combat/locked.rs` then moves the hit to `Fight::absorbed`.
  Checked on about 4,730 hits of 14 captures: no other hit is in this case, once those on
  enemies already at 0 HP are left out. One HP message serves one hit, and comes from 16 ms
  before the copy to 1 ms after. Never seen in co-op.
- `Settings::count_shields` (on by default) adds them to the damage, the DPS and the
  duration wherever Aaru shows them. Always go through `Fight::tally` or
  `Summary::tally` for a figure on display. The history keeps both, so that the setting
  also applies to past fights. The export, the WebSocket and gcsim ignore the setting:
  they give the HP lost, and what shields took apart.
- What an enemy does to itself is in `Fight::self_inflicted`, never in the DPS: what a
  shield does to the boss when it breaks, and most likely the fall of enemies that were
  lifted. Seen on 2026-12-28 in Miliastra, about 0.5 s after Kazuha's plunge: five hits
  of 7.8 to 26.9 million, with no element. The server kept 20,000,000 at most, and the
  stage's own total leaves them out. The game's data has such an ability for monsters,
  `Unique_AbilityCrash` (attack tag `CrashDamage`), but the packets did not name it there.
- Seen on a 7.3 capture of one boss only (25135207, 2026-12-27), with a shield that
  comes back: 98 hits in four phases, and never on the 1,167 hits that took HP.
  6 more hits, in the first 100 ms of these phases, had neither HP lost nor `absorbed`:
  they are not counted, since nothing says where they went.
- Shields of other enemies, and a hit that breaks one, were never seen.

## Shields of the team

`crates/aaru-core/src/combat/shields.rs`, in `Fight::shields` and `Fight::blocked`, exported as
`shield` and `blocked`.

- A shield is a step of an effect, as buffs are: `shields` in `data/buffs.json` lists these
  steps (`GlobalMainShieldMixin` for the team, `EliteShieldMixin` for one character). That of
  the team is put on the world rather than on a character, with whoever made it as its caster.
  A second step goes from one character to the next as they come onto the field: not read.
- Read on 2027-01-01 on 32 recordings: shields of Danica, Citlali, Nicole, Ineffa, Noelle
  and Crystallize. No recording has one that protects a single character (Beidou, Candace...),
  nor one from another player.
- On a character, `absorbed` is never filled. The player's game sends the whole amount of the
  hit in `sent_damage`, and in `damage` what went through: nothing under a shield, and the
  rest when the shield breaks (4,466.6 of 6,719.6 on a Crystallize shield that ended with it).
  Without a shield, the two were the same in every hit looked at.
- The player's game can miss a shield that was just put, and sends the whole amount: that hit
  is in `Fight::taken`, as it was before.
- The object behind a Crystallize shield does not lead to a character: its `from` is `null`.
- The HP of a shield are never told. Its message of kind 16 is the time or the element left.

## Cooldowns

`crates/aaru-core/src/combat/cooldowns.rs`, in `Fight::cooldowns`, exported as `cooldown`.

- No message that tells a cooldown was found. But the game's data ties its start, its reset
  (Sacrificial series) and most changes to steps of effects, which the game does report:
  `data/cooldowns.json` (`tools/build_cooldowns.py`) lists these steps.
- Starts seen: Furina's and Escoffier's skills, Escoffier's and Skirk's bursts, one each. A press
  (`20286`) is also sent when nothing comes out: Furina's second one started nothing.
- Resets: 9 seen with a Sacrificial Sword R5, 0.27 to 0.34 s after the press (0.64 s once),
  never without a press before. In 7 of them, the skill was used again at once.
- "Skill cooldowns", at the bottom of the timeline and folded at first (`recharges.rs`), draws
  `Fight::recharges` (`combat/recharge.rs`): a gauge that is full when the skill is ready, with
  the resets, used or not. Nothing for the fights saved before `Fight::cooldowns`.
- Without a start told by the game, the uses are those of the rotation: one that comes before
  70% of the cooldown is another stage of the skill, and the time left is "about". A skill whose
  cooldown does not start whole with it (Childe, Wanderer, Zhongli) only shows its uses.
- The length is the one of the game's data: what a passive, a constellation or the Anemo
  resonance takes off all along is not counted. The skill is then ready sooner than drawn.
- A strip under each energy gauge (`gauges.rs`, `Fight::burst_recharges`) does the same for the
  burst: gray while it cools down, then yellow until it is used, faint as long as the energy is
  missing. The figure beside the Q is the whole wait. The gauge is brighter only once both are
  there. Works on past fights too.
- Mavuika (from 100 of 200) and Skirk (from 50 of 100) hit harder with more: waiting for it is
  a choice. Only the time spent off cooldown with a full gauge counts for them, and the mouse
  tells how full it was. Seen in exported fights: 121 to 200 for Mavuika, 63 to 79 for Skirk.
- A burst's use is dated by the energy it takes, not by the press, often made early or several
  times. It comes 0.02 to 1.7 s after, but always the same for a character: the wait is right,
  and the strip ends under the Q. On 207 pairs of uses, none comes under the cooldown, but for
  Flins, who has two bursts: no strip for a burst with two numbers, or used too early.
- Checked on 2027-01-02 on four recordings (37 fights): 9 resets of a Sacrificial Sword of 9,
  and no start comes under the cooldown of its skill. Also seen, as the talents say: Flins's,
  Kazuha's and Yae Miko's resets, and the 0.8 s that Arlecchino's attacks take off.

## HP and energy

`crates/aaru-core/src/combat/vitals.rs`, in `Fight.vitals`, exported as `hp`, `energy` and `special_energy`.

- The character on the field and the enemies are told by `[props]`, the rest of the team
  by `[stats]`, with the account's number for the character: `avatar_guid` in `[team]`
  links it to its entity, also after a login straight into a stage.
- `[change]` comes right after the new value, in the same batch, and says why: how much,
  and which particle or orb. Every particle gives one message per character, without an
  amount when the energy was already full.
- Checked on 2026-12-28 on a recorded DPS test of the Miliastra (Skirk, Furina,
  Escoffier, Vodyanitsa): on all 140 changes, the value before plus the amount gives the
  value after. The numbers of particles and orbs match the game's data, elements included.
- Mavuika and Skirk have a resource of their own (property 1007, maximum 77), the only
  two in the data of 7.3. Both read right in real fights: Mavuika on 2026-12-29 in two
  Stygians, 0 to 200, then 0 on her burst (268 of 268 changes add up, everyone at 0).
- Bond of Life is property 2004, in HP, in `Fight.bonds`, exported as `bond`. 2005 is the
  part just paid, back to 0 at once. Read on 2027-01-01 in two fights of one Arlecchino, 83
  changes: `amount` is the exact difference. `[stats]` never has it. Not seen with Clorinde.
  Her normal attacks take 7.5% of it: 70 of 73 losses come 0 to 63 ms after their hit, 3
  come 15 or 16 ms before. The times are left as told.
  Kept apart from `vitals` so that an older version still opens the fight.
- On leaving a stage, the usual team is back before the fight is over: `Fight::fielded`
  keeps its HP, energy and swaps out.
- Who heals is in `[heal]`, one of the combat actions, kept in `Fight::heals`: the character,
  or an object whose owner leads to them. Checked on 2026-12-30 on 12 recordings: 332 of 332
  have the amount of the `[change]` that comes within 1 ms, and none comes twice. It also
  comes at full HP, and for the characters off the field.
- Which effect heals (`Heal::ability`, `combat/heals.rs`): the tag of the packet was empty for
  all 125 heals of one recording, and only six effects of the characters have one in the game's
  data: never seen in a packet yet. But the player's game reports the effect 15 to 63 ms before, among `[reaction]`, in an
  action without a `kind`: `head` has its number, and who is healed as its `caster`, or the
  healer for the whole team at once. Only effects that heal in the game's data count
  (`heals` in `data/buffs.json`). Two that fit: none is told. Some are not reported, such as
  most of Escoffier's.
- Food is known by its tag. It counts as healing, as `Heal::food`, but is nobody's.
- Clorinde can be healed without gaining HP, because of her Bond of Life, and Arlecchino too,
  with her burst among others. The packet does not tell it from a heal at full HP:
  hence "Not received" on screen for both.
- Healing has a block of its own on the page, never in the table of the damage.
- One heal of 150 is from nobody known, on a character at 0 HP (Maguu Kenki): maybe a dish
  that revives. It is shown as "Other".
- What nobody gives without any HP gained is left out: up to 1,000,000,000 at the start of a
  stage.
- Who makes a particle is in `[particle]`, one of the combat actions, kept in
  `Fight::particles`: the character, the effect and the place. The object appears at that
  place up to 47 ms later. An enemy's drop has no such action, but its object names the
  enemy. Checked on 2027-01-01 on the same DPS test: 14 particles by characters, 6 drops,
  and every pickup leads to one of these 20, 0 to 20 ms before its object goes away.
  Only solo: nothing recorded in co-op.
- Not known: other reasons than those listed. Mavuika
  once got 112.5 at a stroke from a talent, not explained.
- `Hit.origin` comes from `data/origins.toml` (`tools/build_origins.py`): the name of the effect
  when it says attack, skill or burst, else the talent that gives its numbers in the game's data
  (`ModifyAbility`), else the object that it creates. Both agree for 96% of the effects that
  have both. An attack with the weapon without any effect is told by its step; for Raiden with
  Electro, it is her burst. What a weapon or an artifact deals stays "Other".
- `Hit.boost`, the reaction that raised a hit (`amplified` and `added` in `[hit]`):
  replayed on three captures with Vaporize, Melt, Aggravate and Spread. Fights without
  any of them have no such hit, and there are never more than the reactions counted.
  Some have none: in the longest fight, 18 hits for 26 Vaporizes and 15 for 16
  Aggravates. Not explained; the 26 Burnings of that fight may play a part.
- `analyze <capture> --export <n>` prints a fight in the open format.

## Enemy resistances

- The server describes each enemy with its resistances (`PROP_RESISTS` in
  `crates/aaru-core/src/protocol.rs`), so a boss of a new version needs no table. The table in
  `data/gear.json` is only for the gcsim export of fights that lack them.
- They are the enemy's own values. In every capture up to 7.3, no packet ever
  changed them during a fight: what Viridescent Venerer, Xilonen or Superconduct
  take away is worked out by the game itself. If the server ever sends a change
  through `[props]`, it is read.
- The Primo Geovishaps have 20% more of their element for good, which the game's data gives and the
  server leaves out (`always` in `data/buffs.json`, from the monster's affixes). It is added to what
  the server tells. Checked on the Cryo one: 21 hits of a shared fight are right with 30%, not with
  10%. The affixes of the Hypostases and the Oceanid, in another folder, are not read.
- Some enemies change their own: +100% with a Fatui's armour or while a Regisvine is
  protected, +200% for a Baptist at first. The packets report the start and the end of
  that effect (`[effect]`, no caster), with its number but without its name.
  `buffs::OwnEffects` finds it from the enemy's list in the game's data (`enemies` in
  `data/buffs.json`): number 2 is the first, after the effects of the affixes marked
  `preAdd`, which are read when the enemy appears (`monster_affix`).
- Those an enemy appears with come in a message of their own (`[first_effects]`), such as
  the protection of a Regisvine. If Aaru starts after that, the usual values are shown.
- It becomes a `Buff` of the enemy on itself, so it is on the timeline, behind each hit and
  in the exports. `Fight::resists` adds every known change, the team's included: shown
  during the fight only, red above the usual value and green below.
- Checked on 2026-12-30: the numbers and steps of 13 kinds of enemies fit their lists, and
  the armour of a Pyroslinger and a Hydrogunner, the protection of a Cryo Regisvine and the first part of an Iniquitous Baptist
  start and end when the damage changes. The amounts give the measured ratios.
- An effect listed twice only counts once (Cryo Regisvine). The Baptist's numbers are one
  lower than in the data somewhere after 14: not explained, and nothing that matters comes
  after.
- When a number up to the last one that matters does not fit the list, or an amount depends on something not known, the
  usual values stay. The same for 5 of the 132 enemies' lists with such an effect, not linked
  to a monster by the game's data. `Actor_SubHurtDelta` (Kairagi) is left out: how it adds up
  is not known. A true shield (Abyss) is not a resistance: its hits deal nothing.
- `analyze <capture> --resists x` prints these effects, and what the same hits deal with
  and without them.
