# What the MIT license does not cover

## Genshin Impact

Aaru is a free fan project, not affiliated with or endorsed by HoYoverse.

© All rights reserved by miHoYo. Other properties belong to their respective owners.

The game's images (downloaded from gi.yatta.moe when they are shown, neither in
this repository nor in the executable), and the names, texts and figures taken from it in `data/`, belong to HoYoverse. The
MIT license gives no right to them.

## Other projects

| What | Where | License |
|---|---|---|
| [Irminsul](https://github.com/konkers/irminsul): game keys | `keys/gi.json` | MIT, see `keys/LICENSE-irminsul` |
| [auto-artifactarium](https://github.com/tawan475/irminsul), a fork of [the original](https://github.com/konkers/auto-artifactarium) | dependency | MIT |
| [paimon-moe](https://github.com/MadeBaruna/paimon-moe): past banners | `data/banners.json` | MIT, Copyright (c) 2021 Made Baruna |
| [gcsim](https://github.com/genshinsim/gcsim): the names it knows | `data/gcsim.json` | AGPL-3.0 since 2026-09-19 |
| [KQM Sim Database](https://db.kqm.gg): rotations, by their authors | `data/rotations.json` | no terms found |
| [animegamedata2](https://gitlab.com/Dimbreath/animegamedata2): the game's data | most of `data/` | HoYoverse's, see above |

`tools/rotations/main.go` is built with gcsim's packages, so that file is under
AGPL-3.0-or-later. It only prepares data: the application contains no gcsim code.

The other dependencies, listed in `Cargo.lock`, are under permissive licenses, or
under MPL-2.0 for `option-ext`. A published build comes with their texts.
