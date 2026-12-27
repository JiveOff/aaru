# Aaru

A Windows application that follows a Genshin Impact session by reading the game's
network traffic, without touching the game: fights and DPS, characters, artifacts,
achievements, wishes, and a Discord presence.

- It only reads. Nothing is injected, modified or sent to the game.
- Data about you stays on your computer, apart from what you choose to show on
  Discord. The wish history is requested from the game's own service, when you ask.
- Other tools can follow your fights through a local
  [WebSocket](docs/websocket.md), off by default.

Aaru needs administrator rights, to read network traffic, and must be started before
the game.

The game's images and the descriptions of talents come from
[gi.yatta.moe](https://gi.yatta.moe), a fan site, asked when they are shown. Like any
site you visit, it sees your IP address and what is asked for. This can be turned off in
the settings. Some settings, off by default, ask another site: each one names it.

At launch, then once a day, Aaru asks GitHub for its latest published version, and
shows an orange dot at the bottom left when there is a newer one. GitHub sees your IP
address, and nothing else about you. Nothing is installed, and this can be turned off
too.

To build it or work on it, start with [docs/HANDOFF.md](docs/HANDOFF.md).

## License and rights

Aaru's code is under the [MIT license](LICENSE). What it does not cover is listed in
[NOTICE.md](NOTICE.md).

Aaru is a free fan project. It is not affiliated with or endorsed by HoYoverse.
Genshin Impact, its images, names and texts belong to HoYoverse.
© All rights reserved by miHoYo. Other properties belong to their respective owners.
