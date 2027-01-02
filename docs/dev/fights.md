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
  `Summary` with `history::append`, in the folder given by `APPDATA`.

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

## Checking a fight file

`crates/fight-engine` reads a genshin-fight file: no packet, no network, and no game data of
its own. `cargo run -p fight-engine -- <file>...` prints what it finds, and the tests of
`crates/aaru-core/tests/combat.rs` pass every fight that they export through it.
`--tables data/damage.json`, before the files, also looks at cooldowns and works out the damage:
see below.

- It says "consistent" or "look closer", never that a fight is real or that someone
  cheated: a file made up with care is consistent too, and so is a packet read wrong
  everywhere. What the file does not tell enough about is counted as not checked.
- Damage: each loss of HP of an enemy must be that of a hit, or of a few hits together, and
  each hit must take its HP. Not checked: the hit that kills, those around a dummy whose HP
  come back or change size, and the last ones before the file ends. Nor those of a boss that
  stops at a share of its HP (1 HP, 0.5%, 5%, 15%, 70% were seen), or what it loses by itself
  in whole tenths of a percent.
- HP and energy of the team: each amount is the one before plus `change`, within its maximum,
  and a burst needs its energy.
- Presses and moves are those of the character on the field, give or take 0.5 s.
- With the tables, a skill or a burst does not come back before the end of its cooldown
  (`src/cooldowns.rs`). A `press` does not tell that it was used: the `energy` event of a burst
  does, and the `cooldown` event with `start` of a skill. Resets, seconds and shares told by the
  file are taken off, and charges counted. `tools/cooldowns.py` finds who can shorten a cooldown in
  the game's data, with the constellation that it takes, and the gear that does (Sacrificial
  series, Thundering Fury, Gambler). With them, and everywhere but in the Stygian Onslaught (the
  Abyss, domains and events can shorten cooldowns without the file telling it), a short wait is not
  checked instead of a finding. 0.3 s are left for the network and hitlag, which took 0.1 s on a
  real cooldown.
- On 37 real fights read as if they were all from the Stygian Onslaught, where nothing excuses a
  short wait: 215 right, no finding (2027-01-02). Bennett, the Raiden Shogun and Yae Miko have no
  start for their skill: it is not checked.
- The same HP loss that no hit explains, ten times or more in a fight, comes from the place: it is
  not checked. Special energy up to 10 points above what its events give is not checked either.
- Buffs do not end before they start, and a constellation's needs that constellation in `build`.
- `build`: levels, refinements and artifacts that can exist, down to the rolls of their
  substats at 4 and 5 stars.
- Not done: the length of the buffs.
- Tried on 159 saved fights (2027-01-01): 137 consistent. Left: energy added twice when its
  reason came 1 to 16 ms after the new value (7), characters whose coming was not recorded
  (10), and losses of HP without a hit (4), 14 of them by one boss, 29121101.
- In 16 of them, changing one confirmed hit at a time by 10% was noticed 282 times out of
  320. The others dealt less than 5: HP are compared to half a point.
- Why some first characters were missing: a team changed from the menu, without a loading
  screen, is announced without its active character. It only appears at the next swap back to
  it: 75 s later in the one recording that shows it (2026-12-27). Aaru goes by who moves
  first (`Combat::moved`): out of 1,953 movements, 5 came from someone else than the character
  on the field, within 0.5 s of a swap.
- A saved fight keeps the amounts that Aaru read that day: a fix only shows on new ones.

### Working out the damage

`src/formula/` does it from `build`, the buffs and the enemy, with `data/damage.json`, made by
`tools/build_damage.py` and `tools/formulas.py`. No character has code of its own.

- `fight-engine --tables data/damage.json --explain <file>` prints each hit as a line of JSON: its
  verdict, the closest amount, the stats and the buffs. To look for what the formulas miss.
- The game's data has the formula of each attack, in reverse Polish notation, under the same
  ability (name or hash) as the hit of the file, or under those of its `gadget`. Its parameters
  come from the talents (`changes`). The attacks made by the animation, arrows of bows
  included, are found by kind and step (`animated`).
- Usual damage: (ATK x multiplier + flat damage) x (1 + damage bonuses) x (1 + CRIT DMG) x DEF x
  resistance, where the formula can also use HP, DEF or Elemental Mastery. Stellar damage
  dealt by itself: no DEF nor damage bonus, but the multiplier of the field, 6 x EM / (EM +
  2000) and the reaction bonuses, the base that the team's passives add, and the final factor of
  some constellations.
  Lunar damage dealt by itself is the same, x 3 for Lunar-Charged and x 1.6 for Lunar-Crystallize
  instead of the field. What passives add to the base (`base` in the tables) comes from the game's
  data.
- A hit that a reaction raised tells it (`reaction`): x 2 or x 1.5 and 2.78 x EM / (EM + 1400) for
  Melt and Vaporize, or a share of `reaction_levels` and 5 x EM / (EM + 1200) as flat damage for
  Aggravate and Spread. Older files only have the `reaction` event beside it: with one within
  200 ms, the hit is tried with and without, and can only be `inferred`.
- What the game sets during the fight (`values`) is not in the file: each value of its list is
  tried. A hit that fits with one of them, or with the stats of up to 1.5 s before or of the last
  skill or burst (0.2 s before, for an attack of the character itself), within 0.02%, is
  `inferred`, apart from `confirmed`. With more than 16 different amounts, it is not checked: one
  would fit by chance.
- `rules.toml` has what is in neither the data nor the file, with the same few shapes for
  everyone: stats kept from the launch, allies counted, energy spent, bonuses of a set or after a
  press, effects that older files leave out. A new character normally needs nothing there.
- An effect can set the damage of the attacks with a tag (`NormalAttack_01`): the number of the
  attack itself is then a placeholder (`set_by_tag`), if nothing changes it.
- `damagePercentageRatio` on an attack goes with the damage bonuses, in spite of its name (`bonus`
  in the tables): measured on Noelle's charged attacks, and right for a hit of Mona's.
- The normal attacks of Varka, Vesna and Mitya are in no file: `add_missing()` makes them from the
  talent that sets their multipliers.
- `limits` in the tables has the game's own limits of a bonus: tags that the attack has or must not
  have, type of attack, heavy attacks, attacks that apply an element. Tags for a whole kind of
  attack (`plain`) can leave a hit out, not prove that it has the bonus. They come before the file's `attacks` and `only`, which are wider.
  Without them, a bonus with `only` is tried with and without, and the hit can only be `inferred`.
- An effect does not count for a hit of the same millisecond, but those of `prompt` do: in
  recordings, the crit bonus of Nefer's weapon and Xilonen's always raise the hit that starts them.
- Attacks of one ability whose numbers are in a round ratio (1.3, 0.9) make hits raised by it fit.
  `[[beside]]` tells them apart by when they come: Nefer's two hits and her shadows, Ineffa's skill
  and Birgitta's hits. `full` of `[[count]]` has the effect that is only there with every charge.
- The damage of a reaction can keep the Elemental Mastery of the hit that triggered it, before what
  that hit gives (Sucrose's Swirls).
- The attacks of Raiden Shogun's and Razor's bursts have the action of a normal attack in the file,
  and count as the burst (`move` in the tables). Her Resolve goes by the
  Energy that the others spent since her last burst (`[[gathered]]`) and the particles, those
  caught with a full bar too (`change` is 0). Up to 5 more are tried, for what was gathered before
  the fight: the same number for all the hits of a burst, the one that explains the most of them,
  if that is more than half (`settle()`). Without a burst of theirs, it is tried at 0 and 60 only.
- Navia's shots on one enemy are not counted: each amount is tried (`volley`).
- `given.rs` completes the buffs of the file. What weapons and sets give for good (Golden Troupe,
  Disenchantment in Deep Shadow, The Catch) has no event in the file: `always` in
  `tools/formulas.py` finds it in the game's data, an effect put on its owner at once, without an end
  nor a condition. If the file has an event for the same effect, that one is used.
- The passives and constellations have an `always` too. When the amount goes by a stat (Emblem of
  Severed Fate, Furina's second passive), it is a `formula` of the stats of that moment, with its
  limit in `most`. `reach` is the type of attack (melee, range, none, default) that some are for only. Without an amount
  that the data tells, the hits it would raise are not checked.
- A passive that adds to the character's own stats for good (Xingqiu's Hydro damage, Kokomi's CRIT
  Rate) has them in `stats`. One that a quest gives (`quest`: Hexerei's, Yae Miko's third) may not be
  there, and the file does not tell: the hit is tried with and without, and is `inferred` if that
  changes it. Aaru has the same for the bonuses it lists, from the packets.
- A bonus that the file tells without its amount takes the `formula` of `always`, if it has one
  for the same ability (Furina's and Nahida's second passives).
- Yelan's HP goes by the elements of the team (`by_elements`).
- A parameter that the talents change in another ability of the same character, and only in one, is
  handed down to the ability it starts (Fischl's second passive). One that starts at 0 and that
  nothing changes stays 0: the ATK part of Xilonen's attacks.
- Yae Miko's sakura gets 80% of her ATK from the passive of a quest (`strengthened`). A Stellar hit
  of that passive within 160 ms tells which ones. Without it the hit is tried without the 80% first,
  then with, as `inferred`, unless another one had it less than 2.5 s away.
- `crates/fight-engine/tests/cases/` has amounts read on the screen in the game and worked out by
  hand, without the engine: each must be right, and refused once raised by 1%. Yae Miko's two
  Stellar hits prove the passive that a quest gives and the base that Sandrone adds (her ATK is
  assumed to reach the limit). Flins' and Columbina's prove direct Lunar-Charged damage; x 1.6 for
  Lunar-Crystallize is proven by two whole fights of Zibai. The buffs of these cases are written by hand: they prove the
  formulas, not that Aaru records the buffs. Only amounts, gear and rules go there: no link, name or UID.
- Not in the file: Arlecchino's Bond of Life (absorbed at the charged attack, then x 0.925 at each
  normal attack).
- Some fights raise the base HP, ATK and DEF of some characters by 20%, and no event tells it: seen
  in the Stygian Onslaught, and for Furina and Xingqiu elsewhere, for a reason still unknown. Their
  highest HP tells it when the file has it. If not, it is supposed when it explains at least three
  hits and more than twice as many as without, which are then only `inferred` (`settle_boosts`).
- Some bosses change all their resistances during the fight (`phases.rs`): +200% then -50%, +120%
  then +70% then -40% were seen. The usual state is always one of them. No event tells it. The change is found from the hits of everyone
  on that boss, among those seen in real fights for that boss (`[[phases]]` in `rules.toml`). When
  any change was tried on any enemy, a file with all its damage raised by 22% had one hit in five
  accepted as a resistance 30% lower. A boss never starts weaker, for the same reason. A new boss
  with phases has hits that are not checked until it has its line. Every hit on such a boss is at
  most `inferred`, in its usual state too: damage changed by the right factor looks like that state,
  and was confirmed before. A hit with too many amounts to say anything still has the change of the others
  around it, and when it fits one of two that are worth the same, it chooses. A boss can appear with
  its resistances raised. Between the end of that and its weakness, one hit can have the usual ones.
  Left open: a factor that undoes a phase exactly (1.3333 for one boss) looks like a
  fight without it.
- A reaction deals damage by itself (`alone.rs`): a share of `reaction_levels`, 16 x EM /
  (EM + 2000), the reaction bonuses and the resistance, without DEF. The hit keeps the ability of the
  attack that triggered it, and is known by its element or by the `reaction` event beside it.
- What a weapon strikes by itself (Skyward Harp, Debate Club) is in `attacks` of the weapon, for
  each refinement, and uses the stats of who holds it. The blessings of the Spiral Abyss and the
  domains that strike (`places`) deal true damage: a number of times `enemy_levels` for the level of
  the enemy. It is proven for one, 45 times.
- A buff for a number of hits counts those before (`taken()`). The file has no kind for some hits:
  from the moment when they could have taken the last one, the next are tried with and without.
- A bonus that starts or ends at the very millisecond of a hit is tried both ways, as `inferred` if
  that changes it.
- What lowers a share of any damage on the enemy (`resist`: Mona's Omen, Ganyu's fourth
  constellation) goes with the damage bonuses, not with the resistance.
- The file only tells an effect when it starts. What was there before the fight is added: what gear
  and passives always give (`always`, with what follows a stat), the `given` rules, and a set that
  is for those off the field (`away`). When the file tells it later, ours ends there.
- An attack or a value can need a talent, or be replaced by one (`needs`: `c6`, `!c6`): the game's
  tests on the talents, read by `needs()` in `tools/formulas.py`.
- What the game counts has its limit in the data (`counted`): each count is tried, up to 12.
- A buff for so many hits (`is_used_up()`): either the whole team takes from one count (Lauma), or
  each holder has their own, the giver too (Shenhe, Xilonen, Nicole...): `counted_alone`, read from
  the game's data. `[[spared]]` has the hits that take none, `[[counted_down]]` a count that the
  game tells after each hit (Song of Days Past), which files of 0.1.6 end one hit too soon.
- Some counts can be found from the hits of the file (`[[stacked]]`). Eula's sword counts exactly,
  seen in four fights (12, 11, 5 and 7): her normal attacks, skill and burst, one per 0.1 s, but not
  the first hit of the burst, nor those of the last 0.6 s, when the sword comes down. Shenhe's
  fourth constellation goes by the hits that her quills raised since her last skill; one more or
  one less is tried too: a hit on two enemies may count once.
- Lauma's Pale Hymn and the CRIT Hits of her first passive also go to Bloom, Hyperbloom and Burgeon
  (`alone.rs`), seen on Durin's.
- What an object raises is only for its own attacks (`alone` in `own`): the water bubble of Nilou's
  first constellation.
- Deathmatch is never in a file: its amount is only known against a single enemy (`one_enemy`).
- The Bond of Life (`[[bond]]`, files after 0.1.6): a hit counts with the amount before its own loss.
  Arlecchino's attacks are worked out from it, not from the amount that the file gives for her
  effect, and it tells whether she is in her Masque. Her ATK in it is the one of the last change of
  the Bond, or a later one: both are tried. 97 hits of two fights, all found. Clorinde's fourth
  constellation is only read from the data: no fight has it yet.
- `[[consumed]]`: an attack that takes several charges at once (Linnea's last hammer, up to 5). The
  file does not tell how many, so each count is tried.
- An attack can come from the talent of a teammate (Nicole's projections): the numbers are those of
  the teammate, the stats those of who makes it.
- `[[lent]]`: what a teammate gives to a reaction of the whole team while something of theirs is
  there, and that no event tells (Qiqi's Herald of Frost). Tried with and without, so `inferred`.
- `[[slow]]`: what Fischl's burst leaves behind takes its stats when she comes back from the raven,
  not in the usual 1.5 s after the press.
- `[[paced]]`: a bonus that the game only works out again from time to time. Furina's second passive
  takes up to 1 s to follow her HP: 14 real hits only fit with the one from before. The data has
  such a pace for others (Nahida, Raiden, Flins): no real hit needed it.
- `[[healthy]]`: Furina's guests hit 10% harder for each member of the team above 50% HP when their
  attack starts, 0.25 to 1.25 s before the hit, by guest. Counted from the `hp` events; when the
  count changes in between, each one is tried, and all of them when the file does not tell the HP.
- `[[highest]]`: amounts of one effect that do not add up. Nicole's weapon gives 26% to who is on the
  field, and 13% to a Hexerei character off it: the file has both for a while.
- `[[marked]]`: a mark on enemies that adds flat damage to the next reaction on them, which no event
  tells (Mizuki's first constellation). With and without, so `inferred`. Her sixth lets Swirl land
  CRIT Hits (`CRITICAL` in `alone.rs`). No real fight with either yet.
- Some constellations have a second text, shown once a quest passive is unlocked: the field
  `MNBPPNEJGMB` (renamed by each version) of `AvatarTalentExcelConfigData`, in `TextMap_Medium`.
  Read both before saying that a constellation does not do something.
- `own` has what the effects of a character raise in some of their own attacks only: by the game's
  names of the attacks, by event of the animation, or by the HP of the enemy. Mostly things that no
  event tells. One with another condition is tried with and without.
- `at_once`: a few effects lower a resistance just before the hit that brings them, which has it too
  (Escoffier, Vodyanitsa, Lauma: seen in real fights). The others come after the hit.
- A bonus can grow with time (`[[grows]]`, Yelan's burst): near a step, the other value is tried as
  a guess. The file does not tell Yelan's while she stays on the field after her burst.
- The Lunar-Charged reaction itself (`thundercloud.rs`): each of those who brought Electro or Hydro
  less than about 5 s ago has 1.8 x `reaction_levels` x (1 + 6 x EM / (EM + 2000) + bonuses), with a
  CRIT of their own. The highest counts whole, the second for a half, the others for a twelfth.
  The file tells that there is a CRIT, not whose: 41 hits of a recording gave all of this.
- The Lunar-Crystallize reaction is the same with Geo or Hydro and 0.96, in two fights of Zibai: 0.6
  of the x 1.6 of direct damage, so a flat bonus counts for 0.6 in each share too. Linnea's first
  constellation does (`on_shares`), Illuga's burst does not, and the reaction takes none of its
  charges. A few hits come from one reaction, the first 0.28 to 0.48 s after it: who has a share is
  settled by that reaction, and is everyone who brought Geo or Hydro since the reaction that set off
  the hits before, however long ago. Nobody knows who did before the fight: the first hits are tried
  with and without them. Lumi deals the same damage beside her own hits, always with a share of
  everyone who brought an element so far. All 120 hits of the reaction in the two fights fit.
- All the shares and CRITs can make up to 64 amounts. Above 16, the more there are, the closer one
  has to be to the hit: a random amount does not fit more often. They are guesses, never sure.
- `[[exposed]]`: a lower resistance that files do not tell, after the giver's presses (Linnea's
  Lumi). It depends on the Moonsign, counted from the characters of `moonsign`.
- A buff that ends at the very moment of a hit can be gone already, when who had it has just left the
  field (Nahida's Elemental Mastery, Lauma's skill 61 ms after the swap), and one that starts then
  can count already: what is launched and the shares of a reaction are tried with and without it,
  and the hit is inferred at most.
- A hit that nothing explains is tried again with what the file tells a little wrong of the buffs
  (`Doubt`), one at a time, and is inferred at most. Each one was needed by real hits, which then fit
  within 0.005%:
  - `Blinking`: Aaru does not tell a buff that is off for 300 ms at most (`BLINK_MS`). Only when
    something else shows it: the same giver gives it back to a teammate just after, casts the burst
    that gives it again, or has no hit to renew it (`[[renewed]]`: 3 s for Tenacity of the
    Millelith, and the normal attacks that count as skill damage do not renew it).
  - `Since`: an attack left behind does not have what was given in the 100 ms before (the Raiden
    Shogun's skill, 63 ms after the start of her second constellation).
  - `Ended`: a buff with a count of hits stays 60 ms more, but not always.
  - `Lingering`: Golden Troupe stayed 7, 106 and 147 ms more than its 2 s on the field.
  - `Arriving` and `Leaving`: a hit told 2 or 3 ms before a swap can be after it. Who leaves has
    nothing of the field left, who arrives only has their own effects.
- The damage of a reaction has no owner in the packets: Aaru takes the last one who triggered it on
  that enemy. With two within 0.2 s, it can be the other one (Xiangling's Overloaded, given to
  Bennett): both are tried.
- A skill pressed again less than 0.3 s before a hit has launched nothing yet: what the one before
  left behind is tried too (Fischl's raven).
- `cached`: some Lunar and Stellar attacks copy the ATK of their owner when they start, and keep
  nothing else of that moment (Odette's partner, Ineffa's relay, Linnea's Lumi), from the game's
  data.
- When more than 16 amounts are possible, those of the very moment of the hit are looked at first,
  if they are 16 at most.
- What `[[blessed]]` and `[[given]]` add is left out while the file tells it itself: the 200 base ATK
  of Mavuika's second constellation counted twice.
- `[[cast]]`: an effect of a press for the whole team, tried with and without when the file never has
  it: Lauma's Pale Hymn and first passive, missing in a file of 0.1.6. What her skill adds to the
  hymn is not told, so up to 36 hits can have it. A recording had 30.
- `moonsign` in `[[given]]`: what a weapon adds at the second level of the Moonsign (Blackmarrow
  Lantern, seen in a real fight, and Prospector's Shovel, not seen).
- `[[infused]]`: the least resistance that an enemy has to an element, when the file says less (the
  Primo Geovishaps, 30% to their own).
- `at_impact`: bonuses for an element that the game does not put among the stats, such as some
  blessings of the Abyss. They are read when the hit lands.
- `unless_all`: Xilonen's second constellation gives its Geo bonus to all, unless her three samplers
  have taken other elements.
- Illuga's burst follows his Elemental Mastery live, and the event keeps the amount of its start:
  one normal attack of Zibai was worth 12,708 while he had 191 more, 12,183 after.
- Nightsoul's Blessing is not in the file: what gear and talents only give then (`[[blessed]]`,
  `[[brighter]]`) is tried with and without, for the characters of `nightsoul`.
- DEF: what lowers the DEF of the enemy (`def%`, 90% at most) and what the attack ignores of it
  (`ignored_def`) multiply each other.
- A buff without its amount leaves its hits out, unless `own` has what the game can give (each amount
  is tried: Neuvillette's first constellation) or a `[[bonus]]` of `rules.toml` works it out
  (Skirk's Extinction).
- Older files have no event for the Pyro, Hydro and Dendro resonances: `rules.toml` has their
  stats, for full teams.
- Skirk's passive raises the skill of the whole team, not only hers.
- Each hit that is not checked has a reason (`reasons`): no gear in the file, a
  buff without its amount, too many possible amounts...
- Findings only come for the characters of `tried`, those compared with real fights: Skirk so
  far. They need at least 10 right hits, nine in ten of the character's hits right, and as many
  right as wrong for that ability. If not, a buff is missing from the file, as in older
  fights, or the rules are wrong: the hits count as not checked. So a file with every hit raised
  shows nothing confirmed, and no finding. The same goes with a teammate of `unread`, whose
  buffs Aaru does not read in full.
  One consequence: when one hit in five is changed, nothing is reported, but these hits are not
  confirmed either. What tells such a file is its share of hits not checked.
- A hit within 0.1 s of a change of what can raise it, on the character or the enemy, is never a
  finding: the file can leave out an amount that lasted a few milliseconds. Seen on a real hit of
  Skirk, 0.46% above, while a teammate's ATK buff was replaced by another. It counts as not
  checked with the reason `changing`: many of them are a sign to look closer, mostly with a buff
  that moves by small steps (Furina's burst).
- GOOD rounds the substats, so they are first brought back to what their rolls give
  (`before_rounding()`): 33 Elemental Mastery is 32.64. Before that, hits were 0.02% off in the
  middle, and up to 0.1% with Melt or Vaporize and little Elemental Mastery. Now half of them are
  within 0.002%, and 99 in 100 within 0.01%. Every value that a 5-star substat can show
  is brought back to within 0.06% of any rolls that give it, 0.1% for 4 stars.
- A hit within 0.05% of the only amount it can have is confirmed. When the data does not tell
  which attack of an ability it is, the hit can only be `inferred`, within 0.02%: with two
  amounts 1.2 times apart, damage raised or lowered by that much would be confirmed. It still
  counts as one without a guess for the findings. Damage without decimals, as read on the screen,
  is cut: up to 1 more is accepted.
- A bonus for an element is one of the character's stats, and goes with them: an attack that
  keeps the stats of its launch keeps it. So do the few effects whose damage bonus is a property
  in the game's data (`damage_stats`), and the Elemental Mastery of Melt and Vaporize. The other
  damage bonuses, and the Elemental Mastery of Aggravate and Spread, are those of the impact.
  Proven on Xiangling's Pyronado, Kazuha's burst and Fischl's raven. Without a rule of
  `[[launched]]`, only summons and skills are tried that way: the steps of a bonus are close enough
  to make a raised normal attack fit.
- Pyronado keeps the stats of a moment about 0.9 s after the press. So what a character leaves
  behind is also tried with each change of its stats in the 1.5 s after the press, but only when
  nothing else fits, and the limit of 16 amounts then counts them all.
- Gear whose bonus depends on the enemy or on a shield (Dragon's Bane, Lavawalker) has `maybe` in
  the tables: the hit is tried with and without, and is only `inferred`.
- Skirk's blades and charged attacks keep the ATK and CRIT DMG of when they were launched;
  damage bonuses, CRIT DMG for an element, flat damage and resistances are those of the impact.
- In Seven-Phase Flash, her normal attacks use the levels of her skill, which gets one more in
  a team of Hydro and Cryo only.
- Alyosha's hounds keep everything of the cast, buffs included: stats read 300 to 600 ms after
  the press gave 124 hits out of 124, those of the hit 11.
- Anastasya's first passive and constellation are shared by the team, and her burst seals the three
  others, who leave her their share: 48% CRIT DMG instead of 12%. No file tells her own amount, but
  the amounts of the others tell when they are sealed.
- The Stellar normal attacks of a skill have no kind in the data: they go with the `action` and the
  `move` of the same step, and only one of
  Stellar-Conduct and Stellar Swirl has its field at a time: that leaves few possible amounts.
- Some attacks have a placeholder in their ability, and their numbers in another one that knows them
  by a name of their own (Nefer's shadows): `handled()` joins them. Her Veils of Falsehood are not
  told: 0 to 3 are tried, 5 from her second constellation. Her burst takes them too
  (`each`).
- Flat damage that an effect adds to a Lunar or Stellar hit comes after the multiplier and the
  bonuses of the reaction, unlike its base: 104,812 on the screen for Zibai's first passive.
- A few characters, such as Lauma and Nefer, start with Elemental Mastery of their own, in a field of the game's data
  that each version renames (`MASTERY`).
- Some amounts that older files leave out are in `rules.toml`: Kazuha's share of his EM and the
  second half of Golden Troupe, which ends 2 s after coming back to the field (`[[untold]]`,
  `[[follows]]`), and the bonus of Aqua Simulacra with an enemy near (`[[near]]`). The distance
  is not told: a hit that only fits without that bonus is inferred.
- A share of a stat can leave out what another effect gave as a share (`NONEXTRA_` in the game's
  data, `@own_em` here): the effects that give such shares are in `extra`.
- A summon can attack when its owner does, but as another talent (Fischl's raven at C6): when no
  attack fits the `action` of the hit, those of its `gadget` are kept.
- Flat damage that an effect adds to an attack known by its animation (Ayato's, Cyno's,
  Arlecchino's, Emilie's, Mavuika's) or by such a name (Xilonen's, Mizuki's, Kinich's, Zibai's) is
  in `added`, by ability: it is not an attack of its own. The file does not tell if
  the effect is there, so the hit is tried without it, then with one of its amounts.
- Mavuika's burst takes all her Fighting Spirit, told by `special_energy`: each point adds a share
  of ATK to the burst, then for 7 s to her normal and charged attacks, not to the sprint. Files that
  tell it have the amount with the ATK of before the fight: it is worked out again (`[[poured]]`),
  for as long as the file says. The points are those at the press: what comes between it and the
  burst is taken too (`change`), but gives nothing. 121.38 were taken once, and 120.25 counted.
- Aaru tells some bonuses without the kind of attack they are for, when the game knows it by the
  animation (Mavuika, Arlecchino, Ayato, Diluc): the `events` of `limits` have it, from the
  game's data.
- Citlali's first constellation goes by her EM: a file can tell it without the 125 EM of her second.
- Flat damage and bonuses that are a share of a stat of who gives them follow that stat during their
  time, though the event tells the amount of their start: `live` in `limits`, read from the game's
  data (Escoffier, Citlali, Nicole: seen in real fights). Nicole's is given at login, before the
  ATK of her team. Both amounts are tried, the one of the hit first. Flat damage limited to some hits is shared by its holders, and who gives
  it takes none of them. When hits are added to one that goes on, as with Citlali's first
  constellation (10, then 13, then 16), `hits` has all those since its start, the used ones too.
- An ATK buff of Vodyanitsa or of her weapon replaces the one before, even if that one seems to
  last longer.
- Older files: without `action` on the hits, it is the last one started, by the `move` events;
  without `swap`, who acts is on the field; and the CRIT DMG of Vodyanitsa's second
  constellation, without an amount, is the 50% of its description.
- `src/formula/clam.rs`: four pieces of Ocean-Hued Clam deal 90% of what their wearer healed in the
  3 s since the first heal, overflow included, out of 30,000 HP at most. Only the Physical RES
  counts: no stat, DEF nor CRIT. Right on the 11 bursts of a recording of 2027-01-02 (Kokomi, with
  Furina healing beside her), two of them at the most. It needs the `heal` events; without them
  the hit is not checked, and one that does not fit is never a finding.
- Aqua Simulacra: the file has its buff, with its times, and 10 charged shots of Yelan around its
  limit fit with it. They had it up to 7.91 m from the middle of the enemy on the ground, not from
  8.12 m on. The game looks every 0.5 s and gives it for 1.2 s: the distance at the hit alone does
  not tell. `[[near]]` is for the files that lack it.
- Not worked out: buffs with `only`
  or without an amount, the Traveler, and bonuses of gear with a condition that no event tells.
- Tried on 2027-01-01 on a shared file of a level 95 Skirk, from Aaru 0.1.3: 48 hits out of 48.
  On a long fight with Anastasya, Odette, Danica and Alyosha, from 0.1.5: 323 hits confirmed and
  296 inferred, out of 628. With all of them raised by 1%, 4 still fit by chance.
- Tried the same day on ten fights of five teams that had never been used to write a rule: 2,607
  hits out of 2,915 fit at the first run (89.4%), none was an alert, and 2,893 after the fixes,
  once the recordings were read again by a version that tells more bonuses.
- On 2027-01-02, every hit has an explanation in the nine fights of the Abyss (543), these ten fights
  (2,915) and the six with Lunar reactions (1,303). With one hit in five moved by 1 to 25%, 3 out
  of 3,300 still fit; with all of them raised by 1%, 5 out of 5,500.
- Her 382 hits in 7 of 159 saved fights, confirmed by code written for Skirk alone, are confirmed
  by this one too. Anastasya's second constellation gives 50% CRIT DMG when she taps her skill:
  files before the version that reads it do not tell.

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
