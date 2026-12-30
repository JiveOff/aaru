# Training

The Training page, off in published builds.

Off since 2026-12-28, asked by Antoine: Aaru can be published before KQM answers
about its rotations. The code is always compiled and linted, but only a build made
with `--features aaru/training` has the page, its setting, the next action in the
overlay and the catalogue (`training::AVAILABLE`). Such a build is for our own
computers only.

- That build needs `data/rotations.json`, which Git ignores: make it with
  `python3 tools/build_rotations.py`, or copy it from a computer that has it. Without
  it, the compiler says that it could not read the file.
- To bring the page back for everyone: have `tools/update.py` make the file too if KQM
  agrees, turn the feature on by default, and restore the KQM entries of
  `config/credits.toml`, `NOTICE.md` and the README (all in the commit that removed them).

The page shows a rotation of `data/rotations.json`. Once the player starts the
training, it follows the rotation while they fight, then reviews the last fight.

- Picking a rotation is only looking at it. `Session` runs from "Start training" to
  "Stop": what is done outside it never counts, and the overlay shows the next
  action only during it. Picking another rotation ends it, and so does closing the
  application. DPS and team in the overlay do not depend on it.
- The catalogue is built by `tools/build_rotations.py` from the KQM Sim Database
  (https://db.kqm.gg, about 6,000 entries). The application itself asks nothing of
  that site. No terms of reuse were found there, and Antoine asked KQM on 2026-12-27.
- An entry is a program with loops and conditions. The tool plays each one once in
  the KQM edition of gcsim (`tools/rotations/main.go`) and keeps the buttons and
  their times. It keeps the opening and one loop when the rotation repeats,
  everything otherwise.
- A step is one button, or one string of attacks with what ends it (`N3C`). The
  Python tool and `steps` in `crates/aaru-core/src/combat/training.rs` must cut them the same way.
- `Progress` aligns what was played with the rotation, cheapest reading first, so
  a skipped or extra button does not lose the player. `Progress::next` is what an
  overlay shows, and `Progress::wait` when to play it.
- The simulated DPS is the author's, with the author's gear.
- During the fight, a burst counts as soon as it is pressed; it is taken back 5 s
  later if it turns out to have failed (`rotation_so_far`).
