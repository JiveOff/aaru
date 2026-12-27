# Publishing Aaru

A plan, written on 2026-12-27: nothing here is built yet, except the `debug` feature.
Today, Aaru is built by hand on Antoine's PC, for Antoine only.

## What a published build must be

Decided by Antoine: a build made for others only sends out data that Aaru chooses,
field by field. The game's raw packets never leave it.

| | Published build | Our own test build |
|---|---|---|
| Command | `cargo build --release --locked -p aaru` | the same with `--features debug` |
| Debug mode of the WebSocket | does not exist: no switch, `&packets=1` ignored, old settings ignored | can be turned on |
| `state`, `fight`, `fight_end` | yes, if turned on in the settings | yes |
| `driver` feature | never | only to check the interface |
| `record`, `analyze`, `presence`, `listen` | not shipped | as needed |

- `server::DEBUG` is the switch. The tests in `tests/server.rs` check that a normal
  build refuses packets even when they are asked for and turned on.
- Never build a release with `--all-features`: it would bring `debug` and `driver`.
- A new message or field on the WebSocket must be documented in
  [websocket.md](websocket.md), without anything that identifies the player.
- No capture, account data or key of the WebSocket in the archive or in CI logs.

## Release workflow

`.github/workflows/release.yml`, separate from `ci.yml`, started by a `v*` tag:

1. On `windows-latest` (the interface's shaders are compiled by `fxc.exe`, which only
   runs on Windows), check that the tag is the version in `app/Cargo.toml`. It
   has been 0.1.0 since the start: an updater needs it to go up each time. The
   version shown by the WebSocket and the exported fights comes from the core's
   `Cargo.toml`: give both the same.
2. Fetch the images (`tools/fetch_images.py`, needs Python and `cwebp`), and cache
   them. They are git-ignored and embedded in the executable: without them, the
   build succeeds but shows no picture. The app's own tests notice it.
3. Run the tests of the whole workspace with the default features, then build with
   the command above. `ci.yml` does not cover the app: this is the only place
   where its tests run outside the PC.
4. Publish a GitHub release with `aaru-<version>-windows-x64.zip` (the executable
   and the licenses), its signature, and notes on what changed.

Only that last job gets `contents: write`, and the signing key. Pin third-party
actions by commit, as `ci.yml` does. Publish as a draft first, and try it on the PC
before making it public: CI cannot play the game.

## To settle before the first release

- **Where to publish.** The repository is private, so its releases cannot be
  downloaded without a token, and a token must never be put in the application.
  Either the repository becomes public, or a second, public one only holds the
  releases.
- **License.** The repository has none, so nobody else may legally reuse the code.
  The archive must also carry the licenses of what it includes.
- **Artwork.** The images belong to HoYoverse. Shipping them in a public executable
  is not the same as having them on one PC.
- **Windows warnings.** Without a code signing certificate, SmartScreen will warn
  about the download, all the more as Aaru needs administrator rights.

## Automatic update

Asked for by Antoine: Aaru updates itself from GitHub's releases.

How it should behave:

1. When Aaru starts, and at most once a day, ask GitHub for the latest release:
   `GET https://api.github.com/repos/<owner>/<repo>/releases/latest`. No account,
   no identifier, nothing about the player. A failure is silent: Aaru must work
   offline.
2. If the version is higher, show it with its notes and an "Update" button.
3. On click, download to a temporary file and **check the signature** with a public
   key built into Aaru. Refuse the file otherwise.
4. Rename the running `aaru.exe` to `aaru.old.exe`, put the new one in its place,
   restart, then delete the old one at the next launch. Windows does not allow
   overwriting a running program, but allows renaming it.

Constraints:

- **Signature, not just HTTPS.** Aaru runs as administrator: whoever could replace
  a release would get administrator rights on every PC. The private key stays in a
  secret of the release environment, with a copy offline: without it, installed
  versions can never be updated again.
- **Never while Genshin is open.** The capture must start before the game logs in,
  so restarting Aaru mid-session loses the session. Offer the update when the game
  is closed.
- **Never a downgrade**, and keep `%APPDATA%\Aaru` readable: a new version that
  changes the files must be able to read the old ones.
- **The rule in `CLAUDE.md`** says that nothing leaves the machine except the
  Discord activity and the wish request. Checking for updates tells GitHub the
  user's IP address: add this exception to the rule, a switch in the settings, and
  a line about it wherever Aaru is presented.

After a game update, `data/protocol.toml` is sometimes the only change. Aaru already
reads a newer copy from `%APPDATA%\Aaru\protocol.toml`: the updater could fetch that
signed file alone, without replacing the program or waiting for a full release.

To look at first: the [`self_update`](https://github.com/jaemk/self_update) crate. It
reads GitHub releases, replaces the running program, and can check archives signed
with zipsign. Not tried here. `ureq`, already used for the wishes, is enough to do
it by hand otherwise.

## Order of work

1. Settle the points above, publishing place first.
2. The release workflow, with a draft release tried on the PC.
3. The updater, tested from one real release to the next.
