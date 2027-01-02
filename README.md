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
  <a href="docs/guide/README.md">Guide</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#is-it-safe">Is it safe?</a> ·
  <a href="#your-data">Your data</a> ·
  <a href="docs/build.md">Build</a> ·
  <a href="https://discord.gg/SxcxNnhSnj">Discord</a>
</p>

Aaru is a free Windows application, in English and French. An
[experimental Linux version](docs/linux.md) exists too.

**Aaru is in beta.** It works, but expect bugs and numbers that are sometimes wrong. If you
see one, [open an issue](https://github.com/JiveOff/aaru/issues/new/choose) or tell us on
[Discord](https://discord.gg/SxcxNnhSnj).

> [!IMPORTANT]
> **Aaru is an unofficial fan project, not affiliated with or endorsed by HoYoverse.**
> Please read [Is it safe?](#is-it-safe) before using it.

https://github.com/user-attachments/assets/47dc365e-6aa5-408e-acf9-9d368e3bb2ae

> [!NOTE]
> **This video shows an older version.** Since then, Aaru has gained
> [a live map and farming routes](docs/guide/map.md), a better interface and a reworked
> overlay. The Training page in the video is not released yet: it is coming soon.

## Features

Click a picture to see it larger.

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/overlay.png"><img src="docs/images/overlay.png" alt="The overlay over a real fight: the DPS of the team at the bottom left, the last actions at the top, the active buffs above the health bar"></a><br>
      <sub>The overlay, over a fight</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/overview.png"><img src="docs/images/overview.png" alt="Aaru's overview: the current team, the last fight and achievements almost done"></a><br>
      <sub>The overview</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/fight.png"><img src="docs/images/fight.png" alt="A fight in Aaru: DPS over time, who is on the field, the energy of each character and the buffs, all on the same timeline"></a><br>
      <sub>A fight, second by second</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/hits.png"><img src="docs/images/hits.png" alt="The details of a hit in Aaru: 870,774 from Odette, with each buff behind it and who gave it"></a><br>
      <sub>A hit and the buffs behind it</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/characters.png"><img src="docs/images/characters.png" alt="A character in Aaru: constellations, talents, stats, weapon and artifacts"></a><br>
      <sub>A character</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/currencies.png"><img src="docs/images/currencies.png" alt="The Currencies page in Aaru: Primogems gained and spent by week, where they come from, and each line"></a><br>
      <sub>Where your Primogems come from (made-up figures)</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/map.png"><img src="docs/images/map.png" alt="The map in Aaru: the player near Dawn Winery, with the chests, quests and teleport points around, and the list of what to show"></a><br>
      <sub>The live map</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/quests.png"><img src="docs/images/quests.png" alt="The Quests page in Aaru: the World Quests done in each region, those still open and the Primogems left"></a><br>
      <sub>Quests, by region</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/route.png"><img src="docs/images/route.png" alt="A farming route in Aaru: 118 Qingxin in 22 steps, listed on the left and drawn on the map of Liyue"></a><br>
      <sub>A farming route</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/images/guide.png"><img src="docs/images/guide.png" alt="The guide of a farming route over the game: the next Clearwater Jade on a small map, 69 m away and 121 m lower, and the closest ones on a circle around Mavuika"></a><br>
      <sub>The guide of a route, over the game</sub>
    </td>
  </tr>
</table>

- **[Fights](docs/guide/fights.md)**: your DPS live, hit by hit, with a timeline of who plays,
  their energy, the buffs behind each hit and your rotation. In the endgame as in the test
  worlds of Miliastra Wonderland. Past fights are kept, and export to [gcsim](https://gcsim.app).
- **[On top of the game](docs/guide/overlay.md)**: an overlay with your DPS, your last actions
  and your buffs, your pity on the wish screen, and the chests around you. On your stream too.
- **[Your account](docs/guide/account.md)**: characters, artifacts, achievements, wishes,
  currencies and inventory, with what is left to farm. Exports for the usual tools, such as
  Genshin Optimizer and StarDB. Aaru reads and writes [UIGF](https://uigf.org) wish histories,
  exports achievements in UIAF, and is listed among
  [UIGF's partner projects](https://uigf.org/en/partnership-list.html).
- **[The world](docs/guide/map.md)**: a live map with chests, quests and underground floors, and
  farming routes that guide you in game, some made by the players of
  [Qiqi's Notebook](https://qiqis-notebook.com).
- **[Beyond the window](docs/guide/beyond.md)**: where you are and who you play on Discord, and
  other tools that can read your fights and your account, once you accept them.

The [guide](docs/guide/README.md) has the details, one page per subject. Co-op has not been
tested yet, the map is in beta, and the Training page is
[turned off for now](docs/guide/overlay.md#training).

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

**We suggest installing it** rather than opening it from your downloads:
[why, how to remove it, and the version without installation](docs/guide/install.md). On Linux,
follow [its guide](docs/linux.md).

Something does not work, or a fight looks wrong?
[Open an issue](https://github.com/JiveOff/aaru/issues/new/choose), with a screenshot. For a question
or an idea, come to [our Discord](https://discord.gg/SxcxNnhSnj).

### Check a download

Each version is signed by its author, and GitHub certifies that it was built from this source
code. [How to check both](docs/guide/install.md#check-a-download) before opening the file.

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

- **To Discord**, on your PC: the activity you chose to show.
- **To HoYoverse**: requests for your wishes and the history of your primogems, crystals and
  resin, when you open those pages in game or ask for them in Aaru. The key they need comes from
  the game, and Aaru never saves it. Also requests for the official map, and for
  the name and the cover of the Miliastra Wonderland stage you enter.
- **To fan sites**: requests for the game's images, to [gi.yatta.moe](https://gi.yatta.moe), and
  for the routes made by players, to [Qiqi's Notebook](https://qiqis-notebook.com).
- **To GitHub**: requests for new versions, their notes and announcements.
- **To [Teyvat.me](https://teyvat.me)**, only if you turn it on: your UID, the parts of your
  account that you choose, and the chests that you open. Bringing your points from its map uses a
  token that you paste, kept only if you want them up to date.
- **To the tools and sites you accept**: your fights and your account, without your UID nor your
  nickname. They can ask by default, and get nothing until you say yes.

Some other settings, off by default, ask another site: each one names it. All of this can be
turned off, except what you ask for yourself. [Every request, with when it is made](docs/guide/data.md).

## Build from source

See [docs/build.md](docs/build.md). To work on Aaru, start with [docs/HANDOFF.md](docs/HANDOFF.md).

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
