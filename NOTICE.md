# Aaru's license, and what it does not cover

Aaru, copyright (C) 2026 JiveOff, is free software: you can redistribute it and/or
modify it under the terms of version 3 of the GNU General Public License, and no other, as
published by the Free Software Foundation. It is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE).

Its source code is at https://github.com/JiveOff/aaru. Each published version has its own,
under the tag of the same name.

Versions up to 0.1.3 were published under the MIT license, and stay under it.

These files stay under the [MIT license](docs/LICENSE-MIT), so that any tool can use them,
whatever its own license: `docs/fight-format.md`, `docs/fight-format.example.json`,
`docs/websocket.md`, `docs/http.md`, `docs/openapi.json`, `docs/websocket-example.html`,
`docs/aaru.proto` and `pages/try/tool.js`. A tool that only talks to Aaru over WebSocket or HTTP, or reads its files,
does not have to be under the GPL.

## Genshin Impact

Aaru is a free fan project, not affiliated with or endorsed by HoYoverse.

© All rights reserved by miHoYo. Other properties belong to their respective owners.

The game's images belong to HoYoverse, and so do the names, texts and figures taken from it.
The GPL gives no right to them. As an additional permission under section 7 of the GPL,
version 3, you may convey Aaru, modified or not, together with them. Those names, texts and
figures are not in this repository: `tools/update.py` makes them into `data/`, and they end
up in the executable.

The application downloads the images from gi.yatta.moe when they are shown, and the official
map with its lists of points from HoYoverse's own sites: this repository only has the images
visible in the screenshots of `docs/images/`, and one screenshot of the game,
`crates/aaru/assets/onboarding/game.webp`, which is also in the executable: it is behind the
radar and the circle in the first launch's question about the chests.

The emote in `crates/aaru/assets/emotes/` is not Aaru's either, and the GPL gives no right to it.

The video in the README shows the game, and its music is "Nephrite of Deshret" by HOYO-MiX:
both belong to HoYoverse.

## Other projects

| What | By | Where | License |
|---|---|---|---|
| [auto-artifactarium](https://github.com/tawan475/irminsul) | tawan475 | `vendor/auto-artifactarium`, with changes listed in its `AARU.md` | MIT |
| [auto-artifactarium](https://github.com/konkers/auto-artifactarium) | konkers | where that dependency comes from | MIT |
| [auto-artifactarium](https://github.com/hashblen/auto-artifactarium) | hashblen | where that dependency comes from | MIT |
| [reliquary](https://github.com/IceDynamix/reliquary) | IceDynamix | where that dependency comes from | MIT |
| [Irminsul](https://github.com/konkers/irminsul) | konkers | `keys/gi.json`, see `keys/LICENSE-irminsul` | MIT |
| [pktmon](https://github.com/emmachase/pktmon) | emmachase | dependency | MIT |
| Shizuka | - | thanks only | - |
| [animegamedata2](https://gitlab.com/Dimbreath/animegamedata2) | Dimbreath | most of `data/`, made when building, not in this repository | © HoYoverse |
| [Project Amber](https://gi.yatta.moe) | gi.yatta.moe | the game's images and the descriptions of talents, not in this repository | © HoYoverse |
| [Qiqi's Notebook](https://qiqis-notebook.com) | its team and the authors of the routes | the routes made by players, not in this repository; its team agreed | none found |
| [gcsim](https://github.com/genshinsim/gcsim) | genshinsim | `data/gcsim.json`: the names it knows | AGPL-3.0 |
| [paimon.moe](https://github.com/MadeBaruna/paimon-moe) | Made Baruna | `data/banners.json`: past banners | MIT |
| [genshin-anomaly](https://github.com/JoLoZ/genshin-anomaly) | JoLoZ | `config/exploration_max.toml`: the highest exploration known per area | Apache-2.0 |
| [StarDB](https://github.com/juliuskreutz/stardb-exporter) | juliuskreutz | thanks only | none found |
| [stardb-exporter](https://github.com/PJK136/stardb-exporter) | PJK136 | thanks only | none found |
| [reliquary-archiver](https://github.com/IceDynamix/reliquary-archiver) | IceDynamix | thanks only | MIT |
| [Genshin Optimizer](https://github.com/frzyc/genshin-optimizer) | frzyc | thanks only | MIT |
| [Starward](https://github.com/Scighost/Starward) | Scighost | thanks only | MIT |
| [UIGF](https://uigf.org) | UIGF-org | thanks only | MIT |
| [Teyvat.me](https://teyvat.me) | tawan475 | thanks only | MIT |
| [GPUI](https://github.com/zed-industries/gpui) | Zed Industries | dependency | Apache-2.0 |
| [GPUI Kit](https://github.com/longbridge/gpui-kit) | Longbridge | dependency | Apache-2.0 |
| [Inter](https://github.com/rsms/inter) | The Inter Project Authors | `crates/aaru-core/src/fonts/`, see `config/LICENSE-inter` | OFL-1.1 |
| [Lucide](https://github.com/lucide-icons/lucide) | Lucide Icons | dependency | ISC |
| [discord-rich-presence](https://github.com/vionya/discord-rich-presence) | vionya | dependency | MIT |
| [tray-icon](https://github.com/tauri-apps/tray-icon) | Tauri | dependency | MIT OR Apache-2.0 |
| [tungstenite](https://github.com/snapview/tungstenite-rs) | snapview | dependency | MIT OR Apache-2.0 |
| [Serde](https://github.com/serde-rs/serde) | serde-rs | dependency | MIT OR Apache-2.0 |
| [Rust](https://github.com/rust-lang/rust) | The Rust Project | language | MIT OR Apache-2.0 |

This table comes from `config/credits.toml`, also shown in the application's settings.

The license of paimon.moe covers the banners: see `config/LICENSE-paimon-moe`. gcsim has
been under AGPL-3.0 since 2026-09-19.

`config/exploration_max.toml` is adapted from genshin-anomaly's table, with the changes
listed at its top. Its license, Apache-2.0, is in `config/LICENSE-genshin-anomaly`.

The fonts of `crates/aaru-core/src/fonts/` are Inter, cut down by `crates/aaru-core/src/fonts/make.py`. They stay under the SIL Open
Font License 1.1, also inside the executable: see `config/LICENSE-inter`.

`tools/build_marks.py` takes the table of the points of Teyvat.me's map. Its license, MIT, is in
`config/LICENSE-teyvat-me`.

`.claude/skills/gpui-kit/` is a copy of GPUI Kit's own guide, under Apache-2.0: see its
`LICENSE`.

`tools/rotations/main.go` is built with gcsim's packages, so that file is under
AGPL-3.0-or-later. It only prepares data: the application contains no gcsim code.

The other dependencies, listed in `Cargo.lock`, are under permissive licenses, or
under MPL-2.0 for `option-ext`. All of them are compatible with the GPL. A published build
comes with their texts, in `THIRD-PARTY.txt`.
