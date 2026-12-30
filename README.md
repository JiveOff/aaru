<p align="center">
  <img src="crates/aaru/assets/logo/aaru.svg" alt="Aaru's logo: a sandstone A with a pyramid of blue light inside" width="170">
</p>

<h1 align="center">Aaru</h1>

<p align="center">
  <b>Ley lines remember. So does Aaru.</b><br>
  A companion for your fights, your DPS, your wishes and your exploration in Genshin Impact.
</p>

<p align="center">
  No OCR: the numbers come from the game's network traffic, and nothing in the game is changed.
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#is-it-safe">Is it safe?</a> ·
  <a href="#your-data">Your data</a> ·
  <a href="#build-from-source">Build</a>
</p>

Aaru is a free Windows application, in English and French. An
[experimental Linux version](docs/linux.md) exists too.

**Aaru is in beta.** It works, but expect bugs and numbers that are sometimes wrong. If you
see one, [open an issue](https://github.com/JiveOff/aaru/issues/new/choose).

> [!IMPORTANT]
> **Aaru is an unofficial fan project, not affiliated with or endorsed by HoYoverse.**
> Please read [Is it safe?](#is-it-safe) before using it.

https://github.com/user-attachments/assets/47dc365e-6aa5-408e-acf9-9d368e3bb2ae

> [!NOTE]
> **This video shows an older version.** Since then, Aaru has gained [the world](#the-world),
> with its map and farming routes, a better interface and a reworked overlay. The Training
> page in the video is not released yet: it is coming soon.

## Features

Click a picture to see it larger.

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/overview.png"><img src="docs/images/overview.png" alt="Aaru's overview: the current team, the last fight and achievements almost done"></a><br>
      <sub>The overview</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/fight.png"><img src="docs/images/fight.png" alt="A fight in Aaru: DPS over time, who is on the field, the energy of each character and the buffs, all on the same timeline"></a><br>
      <sub>A fight, second by second</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/characters.png"><img src="docs/images/characters.png" alt="A character in Aaru: constellations, talents, stats, weapon and artifacts"></a><br>
      <sub>A character</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/overlay.png"><img src="docs/images/overlay.png" alt="The preview of the overlay in Aaru's settings, with an example fight: the DPS of the team at the bottom left, the last actions at the top, the active buffs at the bottom"></a><br>
      <sub>The overlay in a fight, previewed in the settings</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/map.png"><img src="docs/images/map.png" alt="The map in Aaru: the player near Mondstadt, with the chests, oculi and teleport points around, and the list of what to show"></a><br>
      <sub>The live map</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/route.png"><img src="docs/images/route.png" alt="A farming route in Aaru: 118 Qingxin in 22 steps, listed on the left and drawn on the map of Liyue"></a><br>
      <sub>A farming route</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/guide.png"><img src="docs/images/guide.png" alt="The guide of a farming route over the game: the next Clearwater Jade on a small map, 69 m away and 121 m lower, and the closest ones on a circle around Mavuika"></a><br>
      <sub>The guide of a route, over the game</sub>
    </td>
  </tr>
</table>

### Fights

- **Test your builds** wherever you like. The DPS test worlds that players make in Miliastra
  Wonderland are great for it, some with an enemy that never dies: Aaru goes well with
  them, and shows what is behind the total. In Teyvat, hit the nearest enemy to compare two
  artifacts.
- **Live DPS**, for the team and each character: damage, share, crit rate, best hit.
  It runs from the first hit to the last.
- **Shields**: the damage absorbed by enemies' shields, and a switch to count it in the DPS
  or not. The same goes for hits on an enemy whose HP are locked, between two phases.
- **Healing**: who heals, how much HP it gave back, and how much was not received.
- **Where the damage comes from**: each attack, skill, burst, passive and reaction.
- **A timeline of the fight** under the DPS chart: who is on the field and what they play,
  the energy of each character, when their burst was ready, their HP, and the particles
  wasted on a full gauge. Swaps and buffs from just before the first hit are there too. Zoom
  in with Ctrl and the mouse wheel, or switch from the DPS to **each hit**, one by one.
- **Buffs and debuffs** on the same timeline: who buffs whom, when and by how much. Click a
  hit to see what was active when it landed, on your character and on the enemy.
- **Your rotation**, written as it was played, for example
  `Furina E > Skirk E N2Q N5D N5C N5D N5`. It can show walk cancels too, such as `N3W`: this
  is a first try, and can miss some.
- **Reactions** triggered by each character, and the **resistances** of enemies.
- **Endgame modes** are recognized: Spiral Abyss, Imaginarium Theater, Stygian Onslaught
  and Miliastra Wonderland. In some DPS test worlds, Aaru can follow the world's own timer.
- **History**: find any past fight by enemy, character or mode, and pin the ones that matter.
  Choose which ones are listed, by length, place and enemy: the others are hidden, never
  erased. Full details are kept for 90 days by default, or forever if you prefer.
- **Export** to [gcsim](https://gcsim.app), to compare a fight with its simulation, or to
  an [open file format](docs/fight-format.md).

Co-op has not been tested yet: fights with other players may be wrong or incomplete.

### On top of the game

- **Overlay** with your DPS, your team and the last actions you played, off by default.
  Drag its elements where you want them. It hides in scenes and dialogues. The game has to
  be windowed or borderless.
- **Active buffs** on the character you play: where each one comes from, who gives it, and a
  ring that empties with the time left. The amounts can show too.
- **Pity on the wish screen**: your count on each banner, and the 50/50s lost in a row for
  Capturing Radiance.
- **Nearby chests**, off by default: the chests, oculi and challenges left around you, on a
  radar, in a circle around your character, or both.
- **In your stream**: OBS's Game Capture only takes the game, not the overlay, which is
  another window. Turn on "Overlay for OBS" in Settings > Overlay and streaming, then paste
  its address in a Browser source: it shows on your stream too. Off by default.
- **Training** is turned off for now. It follows a rotation with you and shows the next
  action in the overlay, as in the video. Its rotations would come from the
  [KQM Sim Database](https://db.kqm.gg). The versions we publish do not contain them, and
  building Aaru does not fetch them, while we wait for KQM's answer on using them.

### Your account

- **Characters** with their stats, weapon and artifacts.
- **Artifacts**: search them by set, slot, main stat or rarity, and sort them by crit value
  or by any stat. Substats that are not unlocked yet show too. Exported in the
  [GOOD](https://frzyc.github.io/genshin-optimizer/) format, for Genshin Optimizer and
  similar tools.
- **Achievements**: what is left to do, what is almost done, and an export for StarDB
  or in the [UIAF](https://uigf.org/en/standards/uiaf.html) format.
- **Quests**: World, Archon and Story Quests, with what is open, what is left and the
  Primogems of each. For many World Quests, the game does not say what comes first.
- **Wishes**: pity, 50/50s, averages, and how close Capturing Radiance is. New wishes appear as you make them. Aaru
  supports the [UIGF](https://uigf.org) format (StarDB), to import and export. It also
  imports paimon.moe files, and exports CSV for spreadsheets.
- **Inventory**: materials, weapons and currencies, with a search. Open Feedback in game, and
  Aaru also shows where your primogems, crystals and resin came from and went. This history
  can be exported as CSV, and imported from a file with the same columns: `id`, `currency`
  (`primogem`, `crystal` or `resin`), `amount` (negative when spent), `reason` and `time`
  (`2026-12-24 22:38:13`). Keep the IDs as text: spreadsheets round numbers that long.
- **What the game forgets**: it only keeps your wishes for a year, and the history of your
  primogems for six months. Aaru keeps what it has read, and tells you on the overview when to
  open them in game to lose nothing.
- **Export the account** from the overview, in any of these formats, as a file or to the
  clipboard. Each page also exports its own list.
- **To do**: choose the characters and weapons to raise, and see what is missing from your
  bag.
- Several accounts, each with its own data: switch from the top of the menu.
- **Play sessions**: when you played each account, for how long and how many fights. This
  stays on your PC, and can be erased or turned off.

### The world

- **Map**: where you are, live, on the game's official map, with the chests, oculi,
  challenges and Seelies around you, who guards a chest and why it is locked. Everything
  else that the official map has is there too, from its puzzles to the ores, with a search.
  Under the ground, it shows the plan of the floor you are on, or of the one you pick.
  It changes world with you.
- **Names** of nations, regions and places on the map, which can be turned off.
- **What you already found** is marked: the chests opened while Aaru is open, the World Quests
  you finished, and the points you ticked on HoYoverse's interactive map, once you paste its
  list. You can mark a point yourself too.
- **Farming routes** for regional specialties, ores and other materials: from which teleport
  point to leave, among those you have, and what to gather in which order. A guide can lead
  you over the game, and what you gathered is left out until it grows back.
- **Routes made by players**, from [Qiqi's Notebook](https://qiqis-notebook.com), with its
  team's agreement: search them, follow them in game, or let Aaru find one for each material
  that your goals still need.
- **Where you went**, drawn on the map: this session, this week or always. This stays on
  your PC, and can be erased or turned off.
- **Exploration** of each area, with its true percentage above 100% if you want it.

The map, the routes and the exploration are in beta: a point can be missing or in the wrong
place, and a route can be odd. If something looks wrong,
[tell us](https://github.com/JiveOff/aaru/issues/new?template=2-map.yml), even for a small thing.

### Beyond Aaru

- **Discord presence**: show where you are, how much of it you explored, who you play,
  your server and even your DPS. You choose what goes on each line, or turn it all off. Aaru
  reconnects by itself when Discord restarts.
- **In the background**: Aaru can stay in the notification area once its window is closed.
  Its icon turns red during a fight. It can also open there with the computer, to be ready
  before the game: on Windows, once it is installed in `Program Files`. Both are off by
  default.
- **New versions**: a dot at the bottom left tells you when one is out, and a click
  installs it. Aaru checks that it is signed by its author first, then shows what is new.
- **Announcements**: a line at the top of the window when something is wrong, for example
  after a game update.
- **A local WebSocket**, off by default, for your own overlays, web pages and scripts:
  each hit, reaction, buff, wish or achievement as it happens. See
  [its documentation](docs/websocket.md).

- **Your account on [Teyvat.me](https://teyvat.me)**, off by default: a fan site that follows
  an account over time. With an import key that you make there, Aaru sends the parts you
  choose each time you log into the game, or as they change with the live sync. This is a
  first try.

## Getting started

**[Download the latest version](https://github.com/JiveOff/aaru/releases/latest)**: the file
ending in `setup.exe`.

You need Windows 10 or later, and administrator rights, which Windows requires to read
network traffic. Aaru is a single executable: it adds no driver and needs nothing else. So
far it has only been tried on Windows 11.

1. Open the file and accept when Windows asks for administrator rights.
2. Click **Install**, or **Open without installing** to have a look first.
3. Then start Genshin Impact, let it load, and enter through the door on the title screen.
4. That's it: your characters appear when the game connects, and your first fight with
   your first hit.

The order matters. The key that makes a session readable is only sent when you go through
that door. If you were already in the world when you opened Aaru, close the game and start
it again.

Windows may say that the publisher is unknown: Aaru has no paid certificate. Only go on if
the file comes from this repository, see [Check a download](#check-a-download).

A game update can break Aaru until it is adapted to it.

### Install it or not

Both work, with the same features except opening with the computer, and the same data. You
can install later, in Settings > General.

**We suggest installing it.** Aaru needs administrator rights each time it reads the game's
traffic, and a program with such rights is better kept out of the Downloads folder, where
any other program can change it. `Program Files`, where Aaru goes unless you choose another
folder, can only be changed by an administrator. Aaru then opens from the Start menu.

**Without installing**, you can also take the file ending in `windows-x64.zip`: unzip it
where you want to keep Aaru, open `aaru.exe`, and choose **Open without installing**.

**To remove it**, use Uninstall in Windows' list of installed apps, or in Aaru's settings.
Your fights and wishes stay on your PC, unless you tick the box to delete them too. Without
an installation, delete the file, and `%APPDATA%\Aaru` for your data.

**On Linux**, there is an experimental version: the file ending in
`linux-x64.tar.gz`, when the version has one. It can install itself too: its
[guide](docs/linux.md) is inside.

Something does not work, or a fight looks wrong?
[Open an issue](https://github.com/JiveOff/aaru/issues/new/choose), with a screenshot.

### Check a download

Each version comes with two proofs that nobody else can make. Both are checked on the file
you downloaded, before opening it, with its version in place of `x.y.z`. For the archives,
put their name in place of the installer's:

- **Signed by its author.** Download the `.asc` file of the same name too, then, with
  [GnuPG](https://gnupg.org):

  ```
  curl -L https://github.com/JiveOff.gpg | gpg --import
  gpg --verify aaru-x.y.z-setup.exe.asc aaru-x.y.z-setup.exe
  ```

  It must say "Good signature", with the fingerprint
  `5618 D814 2A9C 85A8 9BE0 072B 2AE3 B4CF A240 6B91`. A warning that the key is not
  certified is normal: GnuPG does not know its owner.
- **Built from this source code**, by GitHub, with [GitHub CLI](https://cli.github.com):

  ```
  gh attestation verify aaru-x.y.z-setup.exe --repo JiveOff/aaru
  ```

An Aaru that shows "Unofficial build" at the bottom left was built by someone else, or by
you. Its absence proves nothing, as anyone can change the code: only the checks above do.

## Is it safe?

**To our knowledge, nobody has been banned for passively reading the game's network
traffic**, as Aaru does. Other community tools, such as
[Irminsul](https://github.com/konkers/irminsul), work the same way. But this is not a
guarantee, and Aaru itself is new, so few people have used it.

### How it works

The game and its server exchange network packets. Aaru receives a copy of them from
[Packet Monitor](https://learn.microsoft.com/en-us/windows-server/networking/technologies/pktmon/pktmon),
a tool included in Windows, then decrypts and reads that copy on your PC.

There is no OCR: Aaru never looks at your screen to guess a number. Damage, stats and
artifacts are the exact values the game exchanges with its server.

What Aaru **does not** do:

- inject code into the game, read or change its memory, or open its process;
- change its files;
- change, block, delay or send any game packet;
- press keys, click, or play in your place;
- record your keyboard.

What it **does**, besides reading packets:

- look for the game's name in Windows' list of running programs, to know when it is open;
- with the overlay on, draw a separate window above the game's, and read the position of
  the game's window to follow it;
- when you ask to read your wishes from the game's cache, or to copy their link, read the
  game's log and the cache of its built-in browser to find the link to your history, then
  ask HoYoverse's own service for it;
- when you open Feedback or the wish history in game, find the key of that page in the
  packets, ask the same service for your history, then forget the key.

### What HoYoverse says

- Its [2020 announcement](https://www.hoyolab.com/article/18005) targets third-party
  software used to exploit the game or to make artificial progress. As we read it,
  Aaru does neither.
- Its [Terms of Service](https://genshin.hoyoverse.com/en/company/terms) are broader. They
  forbid reverse engineering, which may cover decrypting the game's traffic, and any use
  that is not expressly authorized. They also let HoYoverse suspend an account at any
  time, for any reason.

We know of no official statement that allows tools like Aaru, or that names them as
forbidden. HoYoverse has not approved Aaru, and its position can change.

### Disclaimer

**You use Aaru at your own risk.** It is provided "as is", without warranty of any kind. To
the extent permitted by law, its authors accept no liability for any consequence of its
use, including a warning, a suspension, a ban, or the loss of an account or of data. If
you are not willing to take that risk, do not use Aaru.

## Your data

Aaru has no server, no account and no telemetry. What it knows about you is stored in
`%APPDATA%\Aaru`, on your PC. Only this goes out:

| What | To | When |
|---|---|---|
| The activity you chose to show | Discord, through the application on your PC | While you play. Can be turned off |
| Requests for your wishes, and for the history of your primogems, crystals and resin, with the key the game got for it | HoYoverse's own service | When you ask for it in the menu of the Wishes page, and when you open Feedback or the wish history in game. The second can be turned off. Aaru never saves the key |
| Requests for the game's images and the descriptions of talents | [gi.yatta.moe](https://gi.yatta.moe), a fan site | When they are shown. Can be turned off |
| Requests for the images of the official map, its lists of points, its place names, the plans of its underground floors, its recommended routes, and what players wrote about a point | HoYoverse's sites | When you open the Map page, show a kind of points or a route, click a point or a chest, see the question about nearby chests on the welcome screens, or show the map in the overlay. Turned off with the previous one |
| Requests for the routes made by players: lists, what you search, what your goals need, the routes you open, and the points they go through | [Qiqi's Notebook](https://qiqis-notebook.com), a fan site whose team agreed | When you choose "By players" in the Routes tab. Can be turned off |
| A request for Aaru's latest version | GitHub | At launch, then every 5 minutes. Can be turned off |
| A request for the notes of Aaru's versions | GitHub | At launch after an update, until you close the window that shows them, and when you open Release notes in the settings. Turned off with the previous one, unless you click to load them |
| A request for the announcements about Aaru | GitHub | At launch, then every 10 minutes. Can be turned off |
| The download of a new version | GitHub | Only when you click the orange dot |
| Your UID and the parts of your account you chose, with your import key | [Teyvat.me](https://teyvat.me), a fan site | Only if you turn it on. Each time you log into the game, when you click Send now, and as your account changes if you turn on the live sync |
| A token that you made on Teyvat.me, to read the points marked on its map | [Teyvat.me](https://teyvat.me) | Only when you paste it in "Import my points". It can read your whole account there: Aaru uses it once, then forgets it |

Some settings, off by default, ask another site: each one names it.

Like any site you visit, these see your IP address and what is asked for, which often
tells gi.yatta.moe which characters you have, and HoYoverse which part of the map you
look at.

The import key for Teyvat.me is kept by Windows, in its Credential Manager, and not with your
settings. On Linux, it is in a file that only you can read. What was sent stays on the site
when you turn this off: it is deleted there.

With the WebSocket on, programs on your PC that have its key can follow your game: fights,
place, wishes, items. Only give it to tools you trust.

## Build from source

On Windows, with [Rust](https://rustup.rs), [Python](https://www.python.org) 3.11 or later,
Git, and the Windows SDK, which has the shader compiler `fxc.exe`:

```
git clone https://github.com/JiveOff/aaru
cd aaru
python tools/update.py
cargo build --release --locked -p aaru
```

The second to last command gathers the names and figures of the game, which are not in this
repository: it takes about 90 seconds, and is only needed again when the compiler says so.

The application is then `target\release\aaru.exe`, and says "Unofficial build". The right
version of Rust is installed by itself.

This copy does not ask for administrator rights by itself: start it as administrator, or
make it ask, like the published one:

```
powershell -ExecutionPolicy Bypass -File tools\ask_admin.ps1 target\release\aaru.exe
```

To work on Aaru, start with [docs/HANDOFF.md](docs/HANDOFF.md).

## Thanks, license and rights

Aaru stands on the work of many others, first of all
[auto-artifactarium](https://github.com/konkers/auto-artifactarium),
[Irminsul](https://github.com/konkers/irminsul) and
[reliquary](https://github.com/IceDynamix/reliquary). The full list is in
[NOTICE.md](NOTICE.md) and in the application's settings. None of these projects endorses
Aaru.

Aaru is free software under the [GNU GPL](LICENSE), version 3: you can use it, change
it and share it, as long as what you share stays under the same license, with its source code.
It comes with no warranty. The versions up to 0.1.3 are under the MIT license.
[NOTICE.md](NOTICE.md) lists what the GPL does not cover, and the few files that stay under
MIT for the tools that work with Aaru.

Genshin Impact, its images, names and texts belong to HoYoverse.
© All rights reserved by miHoYo. Other properties belong to their respective owners.

---

### AI disclosure

Most of Aaru's code is generated by AI, with Claude Opus 5.6, a model made by Anthropic.

I direct the whole project, review some of the pull requests, and care about the quality of
the code as much as how Aaru looks and feels to use. The code has automated tests, and I try
Aaru in the game too. It is made to be useful to players, and nothing else.
