# Account data

Wishes, play sessions, achievements, inventory, goals, and one folder per account.

## Accounts

- `%LOCALAPPDATA%\Aaru\data\accounts\<UID>\` (`~/.local/share/Aaru/accounts/<UID>/` on
  Linux) holds one account's `characters.json`, `account.json`, `history.jsonl`, `marks.json`,
  `wishes.json`, `gifts.json` and the `fights` folder. Settings, `protocol.toml` and `tools.toml` are in
  `%APPDATA%\Aaru` (`~/.config/Aaru`) and are shared.
- Older versions kept everything in `%APPDATA%\Aaru` (`~/.config/Aaru`). An ordinary launch
  moves it (`folders/migration.rs`): the files are copied, the copy is committed by renaming
  `accounts.new` to `accounts`, and only then are the originals deleted. `settings.toml`,
  `protocol.toml` and `tools.toml` only move when the config folder is not the old one, as with
  `XDG_CONFIG_HOME` set; everything else leaves the old folder. When that cannot be done, for
  example while another Aaru is still closing, this launch uses the old folder and the next one
  tries again.
- Links to the accounts are left in the old folder, for an older Aaru started again. They are
  temporary: see "Links for older versions" in `docs/releases.md`.
- The UID is only known with the profile, which may come after the characters
  and the inventory. Until the character list arrives, messages about the player
  are set aside and the account on display does not change; then the previous
  one is saved and cleared.
- The list under the player's name (`view/accounts.rs`) shows another account. While the
  game provides one, the others are greyed out: what it sends would go to the wrong one.
- Settings, Accounts deletes everything kept about one, after a confirmation. The folder is first
  renamed `<UID>-<time>.deleted`, all or nothing, then removed in the background, or at the next
  launch if Aaru was closed too early. Not for the account being played, which would be
  written again. A new file must be added to `ALL` in `crates/aaru/src/accounts.rs`: it is how
  the data from before the split, at the root of `accounts/`, is told apart.
- When a login starts while saved data is on display, the window goes back to the loading
  screen until the profile arrives (`Stats::advance`), once per login: the pages would
  change piece by piece. It then opens on the same page.
- `Realm::of` tells the server from the start of the UID: 1, 2, 3 and 5 are China, 6
  America, 7 Europe, 8 and 18 (ten digits) Asia, 9 TW, HK, MO. An unknown start shows no
  server. Checked on 2026-12-29 against the Chinese wiki (wiki.biligame.com/ys).
- On Discord, the rank and the server are on the second line for new installations only:
  the lines already saved in the settings are the player's choice, and stay.
- `Roster::is_of` assumes the upper half of a character's GUID is the UID. This
  is not confirmed. If wrong, a reconnection only reloads the account from disk.
- Files from before this split go to the account with the same nickname and a
  character in common. Fights of several accounts already mixed in one history
  stay together.
- Fights are not saved if the profile never arrives.
- The game does not send the profile again when the player edits it. The new picture,
  namecard and signature each come in their own message, seen on a 7.3 capture. The
  nickname was not tried: a change only shows at the next login.

- The character list only comes at login. Someone obtained since comes alone, in the
  same form (command 6704, field 11, on a 7.3 recording of Amber joining), recognized
  by its shape. Whether a wish sends the same message was not seen.
- Characters lent by a quest, a domain or a trial event come through the same messages,
  with a GUID that also holds the player's UID. What sets them apart: `avatar_type` is 3
  instead of 1, `trial_avatar_info` (field 9) is there, and there is no friendship.
  Their gear is in that field, not in the bag. `Roster::lent` has those of the current
  team, shown with a "Trial" tag; they are never saved nor counted with the player's.
  `Roster::played` gives the one on the field: use it, and not `character`, for a fight.
  Their fights are not among the recent ones of the player's own (`Summary::lent`).
  The game also tells when they leave (command 21107), but the team sent just before is
  enough. Seen on a recording of a banner trial, on 7.3.
- The Miliastra Wonderland and the Stygian Onslaught play copies of the player's characters,
  also of type 3 and with field 9, but without its first number (9.1), which says who is lent.
  The copies are left aside, and the player's own counts as played: no tag, and the fights are
  on their page. No exception in 26 recordings, up to 2026-12-31, with lent characters of a
  banner trial and of quest domains (type 2 there). The Theater and the Abyss were not seen.
  Level, constellations and talents were always those of the original, but one copy missed an
  artifact, unexplained: the gear kept with the fight is the original's.

## Play sessions

- `crates/aaru-core/src/account/sessions.rs`, one `sessions.json` for each account, shown in the settings. A session is
  extended by each message that the game sends once the player is known (`Model::play`), so its
  end is the last one, not when Aaru noticed. It starts with the profile, seconds after the login.
- Back within 5 minutes, it is the same session, without the time away: a cut connection, a
  crash. After 30 s without a message, that time does not count, a computer asleep included.
- Saved once a minute and at the end, to a file renamed once complete: nothing else could give
  these sessions back. A damaged file is set aside as `sessions.damaged.json`. One that cannot be
  read is left alone, and read again before the next save.
- With the game already open when Aaru starts, nothing is counted before the next login: the
  player is not known. The fights shown beside a session are those of the history.

## Wishes

- The in-game history is a web page. Its address, with a key valid for a day, is
  in the cache of the game's browser: `webCaches/<version>/Cache/Cache_Data/data_2`
  in the game folder, itself found in `output_log.txt`. This is how StarDB's own
  tools do it. `Link` hides the key from `Debug`; keep it out of errors too.
- The game forgets old wishes, so `wishes.json` cannot be rebuilt.
- Records without the game's ID (paimon.moe, some StarDB exports) cannot be
  matched one by one: they only fill periods that nothing else covers.
- 50/50s compare each 5-star with `data/banners.json`, made from paimon-moe
  (MIT): nothing in the game says what was featured. The first 5-star of a
  history says nothing when featured, since it may have been guaranteed.
  Won after three losses in a row, it is marked "Radiance", which is certain then. Capturing
  Radiance can come earlier: the history does not tell it apart, so it stays "Won". In the
  figures and for tools, both count as won.
- `History::radiance` counts the 50/50s lost in a row since 5.0, in the "Radiance" figure.
  Official since 2025-02-10 (hoyolab.com/article/32168979): after three, the next one is
  won. The page only states that. The chances after one or two losses are the community's
  models (github.com/OneBST/GGanalysis), which disagree with one another on what a win
  does to the count: do not show them as facts. Counting from 5.0 is an assumption too.
- A wish appears as soon as it is made (`[wish]` in `protocol.toml`), marked
  `live` with a made-up ID. **Update** replaces it with the game's own record,
  which comes up to about two hours late. Exports leave live wishes out: another
  tool would count them twice. The page says so on each of them, and above the
  figures how many there are and what to do. An item unknown to Aaru leaves the
  whole result out until the next update.
- `Wish::radiance` keeps what the result of a 5-star said of Capturing Radiance (`radiance` in
  `[wish]`), and passes to the game's own record. Nothing shows it yet: a 5-star that says no is
  still to be seen. It is about the whole result, so two 5-stars of one ten-pull share it.
- UIGF: compared with v4.2 on 2026-12-28. Its Genshin part has the same fields as
  v4.1. The standard asks the application to link to https://uigf.org: the link is in
  the settings (`config/credits.toml`). Wishes imported without the game's ID leave with
  a made-up one.
- Achievements are copied in UIAF v1.1 (`Account::uiaf`), read by Snap Hutao and
  TeyvatGuide from the clipboard. Its standard only lets an application declare
  support for it if it also imports it, and Aaru does not: write "export", not
  "supports UIAF". Pasting into one of these tools was never tried.
- The game sends the whole list of achievements when entering Teyvat or the Miliastra's
  lobby (19 times out of 19), never when entering one of its stages (0 out of 7), nor,
  judging by the sizes, at a login straight into a stage (14 captures, 2026-12-28).
  Whether rewards were claimed is unknown until then (`Progress::rewarded`).
- paimon.moe does not read UIGF, and the JSON import of its settings erases its data.
  It reads our CSV (Wish > Import from Excel), unless there are chronicled wishes. Read
  in its code, never tried on the site.
- Seen in a capture: a single wish and a ten-pull on the character banner, with
  3-star weapons and a 4-star character. Never seen: a 4-star weapon, a 5-star, a
  character the player did not have, other banners.

### Characters that no wish gave

- `crates/aaru-core/src/wishes/gifts.rs`, shown by `crates/aaru/src/view/gifts.rs` on the Wishes page.
  A character counts for one copy, each constellation for another, and so does a Stella Fortuna not
  used yet. Less the wishes for that character, the rest came from elsewhere, or from a wish that
  the game forgot: nothing tells them apart, so only the player says it.
- Each character has two Stella Fortuna in the game's data, 1100 (or 5000 from the character 100 on)
  and 6000 plus its number. Both are counted. Which one an event gives was not seen in a capture.
- Copies past the sixth constellation are not known: the game turns them into something else.
- The Travelers, their doubles and the Manekins are left out.
- `AvatarInfo.born_time` (field 23) is when a character was obtained: there for all 105 of an account
  that started in 2020, and within a second or two of four arrivals. Lent characters may have a
  made-up one. Constellations have no date.
- While Aaru is open, `[gain]` in `protocol.toml` gives the reason (`gifts::received`). Seen: three
  characters given by quests, and a constellation from a wish, which is left to the wishes. Not
  seen: anything given by an event or bought in the shop. An unknown reason is left to the player.
  Two messages may tell the same gain: within 5 s, the second one is ignored.
- `gifts.json` is what the player typed and what arrived while Aaru was open. It is read again before each change, and a damaged
  one is set aside.

## History of the currencies

- The Currencies page of the menu, under Wishes (`crates/aaru/src/view/ledger.rs`).
- When the player opens Feedback, the game asks its server for a key (`GetAuthkeyRsp`,
  recognized by its shape in the library). `crates/aaru/src/ledger.rs` uses it once, in a thread of its
  own, and drops it. The same with the wish history, which updates the wishes.
- The Wishes page has no Update button since 0.1.5: opening the history in game is enough. "Read
  from the game's cache", in its menu, is for who opened it before Aaru, or turned the switch off.
- Tried in the game on 2026-12-30 with the name "csc" (`feedback` in `protocol.toml`): it reads.
  If the game ever changes it, nothing happens, and the copied diagnostic gives the new one under
  "Web page". Still to check: whether the time is on the server's clock.
- The service is the one Starward uses (`hk4e_self_help_query`): 20 lines per answer, newest
  first, for six months according to HoYoverse's support. `hk4e-api-os.hoyoverse.com`, found in
  older tools, is said not to answer anymore.
- `ledger.json` keeps what the service forgets. The reasons are texts, in the language they were
  asked in: after a change of language, everything still available is read again.
- The game forgets the currencies after six months, and the wishes after a year since version 4.5
  (genshin.hoyoverse.com/en/news/detail/122817). A month before what followed the last reading
  starts to go, a line on the overview says so (`crates/aaru/src/view/reminders.rs`). A wish seen live is
  not a reading: its ID is not the game's. Before 0.1.5 `wishes.json` did not tell when it was
  read, so the newest wish read stands for it.
- CSV (`crates/aaru-core/src/wishes/ledger_files.rs`): `id`, `currency` (`primogem`, `crystal`, `resin`), `amount` (negative
  when spent), `reason`, `time` (`2026-12-24 22:38:13`, as the game gives it).
  One bad line refuses the whole file. Spreadsheets round the 19 digits of an ID: many IDs that
  look rounded are refused too, or the same line would come twice.
- An imported line never replaces one already there, and the next reading replaces it. It is marked
  `imported`, so that a reading does not stop at it: the file may have gaps. Its reason may be in
  another language: it takes the words of the lines that both have, when they tell which is which.
  `ledger.before-import.json` keeps what was there before the last import.
- Weapons and artifacts have such a history too. Left out: far more lines, for little.

## Inventory

- Materials, weapons and artifacts come with the whole inventory at login (`[items]`).
  `Roster::change` then follows what is won, spent, raised or destroyed, and the
  currencies. These messages have no number in `protocol.toml`: the library
  recognizes them by their shape. An item only counts if the upper half of its GUID is
  the player's. `analyze --bag x` counts them in a capture, by command. On 5 real
  captures of 7.3 (2026-12-27): items change with 21789 (57 materials, 9 pieces of
  gear), are deleted with 24623, currencies come with 28404 at login then 6427. The maintainer
  saw an amount go up live when picking something up.
- An artifact's substats not unlocked yet come in a list of their own (field 8 of
  `Reliquary`, `Artifact::inactive_subs`). They are shown greyed out and exported as
  `unactivatedSubstats` (GOOD version 3), and count in no stat, crit value or gcsim
  export. `analyze <capture.jsonl> --bag x` counts them.
- `Artifact::subs` has each roll, oldest first: the first one of a stat is its `initialValue` in
  GOOD version 3, as Irminsul reads it. Without it on every substat, Genshin Optimizer's
  "Reshape" finds no artifact. Its import code, run on 2026-12-31 on made-up artifacts of every
  rarity, accepts these values.
- Genshin Optimizer calls 1 and 2-star artifacts "Invalid": it only knows 3 stars and more. They
  are hidden by default, as the 3-star ones, unless a character wears them (`HiddenRarities`).
  The choice is kept in the settings and made on the Artifacts page, which it filters along with
  every list of the account that leaves Aaru (GOOD and Teyvat.me). What a fight was played with
  is exported whole. Wherever one exports, the rarities left out are told.
- Sorting artifacts by a stat (`Artifact::standing`): main stat first, then substat, then
  substat not unlocked yet, each by value; those without it come last.
- The currencies are properties of the player, sent before the characters at login:
  `accounts.rs` sets them aside like the inventory. Resin is left out, since it grows
  with nothing sent.
- `data/materials.json` gives each item its kind. What the bag never shows (cards,
  outfits, furnishing blueprints) is not in it, and neither are furnishings.
- GOOD keys are checked against Genshin Optimizer's own list of materials: all there
  on 2026-12-27. Its import ignores `materials`; other tools read them. Quest items are
  not exported, because some are named like a real material.
- "Export the account" on the overview gathers every format (`Stats::export_window`), each with
  the tools that read it. The pages keep their own buttons.
- A page exports whole lists, whatever its filters besides the rarities (`good::Part`). Read in
  Genshin Optimizer's code on 2026-12-29: a list missing from the file changes nothing there,
  but by default the import deletes the artifacts and weapons missing from a list it has. So
  when the hidden rarities leave nothing, there is no list rather than an empty one.

## Raising characters

- A constellation unlocked while playing is read in `[constellation]`. Its numbers come from
  other tools and were never seen in a recording: the maintainer keeps it to try it live. If the
  count does not move when one is unlocked, look there first. The levels that it adds to a
  talent only come at the next login.
- `crates/aaru-core/src/account/planner.rs` turns goals into what is missing. The goals share the bag in the
  order the player chose: what the first one takes, crafting included, is gone for the
  next. Prices are in `data/raising.json`; checked on 2026-12-27 against paimon.moe's
  own tables, for 122 characters and 256 weapons: the few differences are names, two
  mistakes there, and unreleased weapons that share a name.
- Experience is counted in the largest books or ores, all sizes put together. What a
  level cap wastes is not counted.
- A goal is set on the character's page or on the "To do" page, which can also add a
  character: both show and change the same one.
- Goals are in `goals.json`, one file per account, written on each change. One that is
  reached is no longer shown, and is forgotten when another is added or moved.
- `Roster::raise` follows levels, ascensions and talents raised while playing, again by
  shape: a character's GUID with their properties, or with a talent, its former level
  and the new one. **Not seen yet in a real capture**: `analyze --bag x` counts them
  under "levels". Without them, a goal keeps asking for what was just spent, until the
  next login.
- Not done: levels 95 and 100, the domains of the day, an estimate of the resin. The
  Manekins and the Exaiphanes Blade have no price in the game data.
