# What the MIT license does not cover

## Genshin Impact

Aaru is a free fan project, not affiliated with or endorsed by HoYoverse.

© All rights reserved by miHoYo. Other properties belong to their respective owners.

The game's images belong to HoYoverse, and so do the names, texts and figures taken from
it in `data/`. The MIT license gives no right to them. The application downloads the images
from gi.yatta.moe when they are shown: this repository only has those visible in the
screenshots of `docs/images/`, and the executable has none.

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
| [animegamedata2](https://gitlab.com/Dimbreath/animegamedata2) | Dimbreath | most of `data/` | © HoYoverse |
| [Project Amber](https://gi.yatta.moe) | gi.yatta.moe | the game's images and the descriptions of talents, not in this repository | © HoYoverse |
| [gcsim](https://github.com/genshinsim/gcsim) | genshinsim | `data/gcsim.json`: the names it knows | AGPL-3.0 |
| [paimon.moe](https://github.com/MadeBaruna/paimon-moe) | Made Baruna | `data/banners.json`: past banners | MIT |
| [genshin-anomaly](https://github.com/JoLoZ/genshin-anomaly) | JoLoZ | `data/exploration_max.toml`: the highest exploration known per area | Apache-2.0 |
| [StarDB](https://github.com/juliuskreutz/stardb-exporter) | juliuskreutz | thanks only | none found |
| [stardb-exporter](https://github.com/PJK136/stardb-exporter) | PJK136 | thanks only | none found |
| [reliquary-archiver](https://github.com/IceDynamix/reliquary-archiver) | IceDynamix | thanks only | MIT |
| [Genshin Optimizer](https://github.com/frzyc/genshin-optimizer) | frzyc | thanks only | MIT |
| [UIGF](https://uigf.org) | UIGF-org | thanks only | MIT |
| [GPUI](https://github.com/zed-industries/gpui) | Zed Industries | dependency | Apache-2.0 |
| [GPUI Kit](https://github.com/longbridge/gpui-kit) | Longbridge | dependency | Apache-2.0 |
| [Lucide](https://github.com/lucide-icons/lucide) | Lucide Icons | dependency | ISC |
| [discord-rich-presence](https://github.com/vionya/discord-rich-presence) | vionya | dependency | MIT |
| [tungstenite](https://github.com/snapview/tungstenite-rs) | snapview | dependency | MIT OR Apache-2.0 |
| [Serde](https://github.com/serde-rs/serde) | serde-rs | dependency | MIT OR Apache-2.0 |
| [Rust](https://github.com/rust-lang/rust) | The Rust Project | language | MIT OR Apache-2.0 |

This table comes from `data/credits.toml`, also shown in the application's settings.

The license of paimon.moe covers the banners: Copyright (c) 2021 Made Baruna. gcsim has
been under AGPL-3.0 since 2026-09-19.

`data/exploration_max.toml` is adapted from genshin-anomaly's table, with the changes
listed at its top. Its license, Apache-2.0, is in `data/LICENSE-genshin-anomaly`.

`.claude/skills/gpui-kit/` is a copy of GPUI Kit's own guide, under Apache-2.0: see its
`LICENSE`.

`tools/rotations/main.go` is built with gcsim's packages, so that file is under
AGPL-3.0-or-later. It only prepares data: the application contains no gcsim code.

The other dependencies, listed in `Cargo.lock`, are under permissive licenses, or
under MPL-2.0 for `option-ext`. A published build comes with their texts.
