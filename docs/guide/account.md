# Your account

[All pages](README.md)

<p align="center">
  <img src="../images/characters.png" alt="A character in Aaru: constellations, talents, stats, weapon and artifacts" width="830">
</p>

## Characters and progress

- **Characters** with their stats, weapon and artifacts.
- **Artifacts**: search them by set, slot, main stat or rarity, and sort them by crit value
  or by any stat. Substats that are not unlocked yet show too. Exported in the
  [GOOD](https://frzyc.github.io/genshin-optimizer/) format, for Genshin Optimizer and
  similar tools. 1 to 3-star artifacts that nobody wears are hidden by default, on this page
  and in every export (GOOD and Teyvat.me): "Rarity", at the top of the page, chooses which
  ones show.
- **Achievements**: what is left to do, what is almost done, and an export for StarDB
  or in the [UIAF](https://uigf.org/en/standards/uiaf.html) format.
- **Inventory**: materials, weapons and currencies, with a search.
- **To do**: choose the characters and weapons to raise, and see what is missing from your
  bag.

## Wishes and currencies

- **Wishes**: pity, 50/50s, averages, and how close Capturing Radiance is. New wishes appear as you make them. Aaru
  supports the [UIGF](https://uigf.org) format (StarDB), to import and export. It also
  imports paimon.moe files, and exports CSV for spreadsheets.
- **Not from a wish**: the characters and constellations that no wish in your history explains, such as
  those given by an event or bought in Paimon's Bargains. Click one to say where it came from, with
  the name of the event if you like. Aaru does not guess: it may also be an old wish that the game
  has forgotten. What you receive while Aaru is open fills itself in, and can be corrected.
  The page of a character also says when you obtained them.
- **Currencies**: where your primogems, crystals and resin came from and went, once you open
  Feedback in game, in the Paimon menu. This history can be exported as CSV, and imported
  from a file with the same columns: `id`, `currency` (`primogem`, `crystal` or `resin`),
  `amount` (negative when spent), `reason` and `time` (`2026-12-24 22:38:13`). Keep the IDs
  as text: spreadsheets round numbers that long.
- **What the game forgets**: it only keeps your wishes for a year, and the history of your
  primogems for six months. Aaru keeps what it has read, and tells you on the overview when to
  open them in game to lose nothing.

<p align="center">
  <img src="../images/currencies.png" alt="The Currencies page in Aaru: Primogems gained and spent by week, where they come from, and each line" width="830">
</p>

## Several accounts, and export

- **Several accounts**, each with its own data: switch from the top of the menu. Settings >
  Accounts lists them, and can delete the data of one from this computer. The account in the
  game is not touched, but the oldest wishes and currencies cannot be read again.
- **Export the account** from the overview, in any of these formats, as a file or to the
  clipboard. Each page also exports its own list. Files go to your Downloads folder, then to
  the last one you chose.
- **Play sessions**: when you played each account, for how long and how many fights. This
  stays on your PC, and can be erased or turned off.
