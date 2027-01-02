# Publishing Aaru

Started on 2026-12-27. Built: the version and commit shown in the application, the
release workflow, the search for a new version and its installation, the `debug`
feature, the images and the properties of the executable. The repository has been public
since 2026-12-28, and the first version is 0.1.0.

## Versions

- One number for everything, `version` under `[workspace.package]` in the root
  `Cargo.toml`: the window, the properties of `aaru.exe`, the WebSocket, the exported
  fights and wishes. Always three numbers, never a suffix: `crates/aaru-core/src/online/updates.rs` ignores
  anything else.
- Before 1.0.0, raise the second number for something new and the third for fixes only.
- The commit comes from Git when building (`crates/aaru/build.rs`), or from `AARU_COMMIT` when
  the sources were copied without their Git folder, as on the PC. If neither is there,
  only the version is shown.
- "Unofficial build" shows under it, unless `AARU_OFFICIAL` is set when building. Only the
  release workflow sets it, for a tag of this repository. It avoids mix-ups, not lies: the
  code is public. The signature and the attestation are the proof, see the README.

To publish, with the maintainer's agreement each time:

1. Change the version in a pull request, run `cargo check` so that `Cargo.lock`
   follows, and merge it.
2. Tag that commit of `main` with `v` and the version, and push the tag. The workflow
   refuses a tag that is not the version in `Cargo.toml`.
3. Try the archive of the draft release on the PC, and replace its automatic notes with
   `gh release edit v<version> --notes-file <file>`.
4. The maintainer signs it, with the YubiKey plugged into the Mac: `tools/sign_release.sh v<version>`.
   It checks that the files come from the release workflow, signs them (one signature
   each: the Windows archive, the installer, then Linux) and adds the signatures to the draft. Without it, installed versions refuse the update.
5. Replace the notes that GitHub made from the pull requests with ours, in the format
   below, and keep them for `gh release edit v<version> --notes-file <file>`.
6. Publish the draft on GitHub. Only then does the orange dot appear for others.
   Immutable releases are on: nothing can be added or changed afterwards, so the
   signature must be there. The README links to the latest version by itself.

### Release notes

After an update, Aaru shows what changed since the version used before
(`updates::news_since`, `crates/aaru/src/view/whats_new.rs`). It only takes one section of the
notes of each version installed since then, so its title must not change:

```markdown
## What's new

- **DPS chart**: whole numbers under the mouse, without the long decimals.
- **Something else**: one sentence, for players.

## Update from 0.1.1

Anything else, which Aaru does not show.
```

The same section of every published version is in the settings, under Release notes
(`updates::all_news`, `crates/aaru/src/view/releases.rs`).

- The title is exactly `## What's new`, on its own line. Capitals and the kind of
  apostrophe do not matter. The section stops at the next `## ` title, so use `###` inside.
- Without this section, or with an empty one, Aaru shows nothing for that version. The
  notes made by GitHub say "What's Changed": they do not count.
- Short lists, bold, italics, `code` and links. A link must be a full `https://` address: it
  opens in the browser, any other is plain text, as are all of them up to 0.1.5. No picture,
  which Aaru does not download.
- In English only: Aaru in French shows them as they are, under French buttons.
- Start the section with a link to the Discord server.
- To check a draft: `gh release view v<version> --json body --jq .body | grep -i "^## what's new"`.

Nothing is asked at a first installation, nor when "Look for updates" is off. Without an
answer, or while the version is not published, Aaru says nothing and asks again at the next
launch. Closing the window writes the version in `settings.toml` (`news_read`). Versions
before that one did not write it: they count as 0.1.1.

## What a published build must be

Decided by the maintainer: a build made for others only sends out data that Aaru chooses,
field by field. The game's raw packets never leave it.

| | Published build | Our own test build |
|---|---|---|
| Command | `cargo build --release --locked -p aaru` | the same with `--features debug` |
| Debug mode of the WebSocket | does not exist: no switch, `&packets=1` ignored, old settings ignored | can be turned on |
| `state`, `fight`, `fight_end` | yes, if turned on in the settings | yes |
| `training` feature | never, until KQM agrees | if `data/rotations.json` is there |
| `driver` feature | never | only to check the interface |
| `record`, `analyze`, `presence`, `listen` | not shipped | as needed |

- `server::DEBUG` is the switch. The tests in `crates/aaru-core/tests/server.rs` check that a normal
  build refuses packets even when they are asked for and turned on.
- Never build a release with `--all-features`: it would bring `debug`, `driver` and
  `training`.
- A new message or field on the WebSocket must be documented in
  [websocket.md](websocket.md), without anything that identifies the player.
- No capture, account data or key of the WebSocket in the archive or in CI logs.

- Nothing to install: `.cargo/config.toml` puts the Visual C++ runtime inside the
  executable, and the workflow fails if it asks for it. Without that file, for example when
  copying the sources, Aaru does not start on a PC that lacks the runtime. Never tried: a
  PC with nothing installed, and Windows 10, where `pktmon` captures in another way.

## Release workflow

`.github/workflows/release.yml`, separate from `ci.yml`, started by a `v*` tag. It calls
`windows.yml` for the first two steps, and does the third itself:

1. On `windows-latest` (the interface's shaders are compiled by `fxc.exe`, which only
   runs on Windows), check that the tag is the version in `Cargo.toml`.
2. Run the tests of the whole workspace with the default features, then build with
   the command above. `ci.yml` does not cover the app: this is the only place
   where its tests run outside the PC.
   `tools/ask_admin.ps1` then makes `aaru.exe` ask for administrator rights when it is
   opened: without them, it cannot read the network.
3. Prepare a **draft** GitHub release with `aaru-<version>-windows-x64.zip` (the
   executable and the licenses, those of the libraries in `THIRD-PARTY.txt`), its SHA-256,
   and notes made from the pull requests.
   A person publishes it: CI cannot play the game.

`linux.yml` builds `aaru-<version>-linux-x64.tar.gz` at the same time, for the same draft.
It is experimental, so when it fails the draft comes without it and Windows does not wait.

Only that last job can write to the repository and sign, and it runs nothing from the
sources.
A pull request that touches the packaging goes through steps 1 and 2 only.

So does a push to `main`, to fill the cache of compiled dependencies: GitHub does not let
a pull request read the cache of another one, only that of `main`. A release never uses
the cache and compiles everything, so that nothing left there by another run can end up
in the published executable. The date in `rust-toolchain.toml` keeps the compiler still:
with a new one, the cache is worth nothing and the next run compiles everything again.

## Before the repository becomes public

The maintainer's decisions, on 2026-12-27: the repository will be public, under the MIT
license, and the images are downloaded instead of shipped. On 2026-12-29 he chose the GPL,
version 3 only, for the versions after 0.1.3: a closed copy of those is not allowed.

- **Rotations.** `data/rotations.json` holds about 6,000 rotations by KQM's
  contributors, with no terms of reuse, and KQM has not answered yet. The Training page
  is off and the file is no longer in the repository (see
  [dev/training.md](dev/training.md)), but it is still in the history. The maintainer accepts that
  (2026-12-28): what matters is that the executable does not have them. If KQM asks for
  it, everything goes.
- **Pictures and video.** The README's pictures show Training in the menu, and the video
  shows the page and the next action in the overlay, which published builds do not have.
  The maintainer keeps them (2026-12-28), and the README and `guide/overlay.md` say that Training is turned off.
- **History.** Everything becomes readable: every commit, branch, pull request and CI
  log. Checked on 2026-12-28: no capture, UID, nickname, WebSocket key, wish key or
  address of the PC. The commits do carry the maintainer's email addresses, and the
  commits and pull requests links to private Claude sessions, which only
  he can open. Check again just before, as other work is merged in the meantime.
  Do not rewrite the history without his agreement.
- **Video.** The one in the README and `docs/HANDOFF.md` was attached on GitHub while the
  repository was private. Once it is public, check that it plays when signed out, and attach
  it again if it does not.
- **Rights.** `LICENSE`, `NOTICE.md`, the README and the Acknowledgements settings say what
  belongs to whom. Keep `config/credits.toml` up to date when a source is
  added: the application shows it, and `NOTICE.md` must say the same. gcsim has been
  under AGPL-3.0 since 2026-09-19: do not copy its code into Aaru, which is GPL.
- **HoYoverse.** Its [fan rules](https://www.hoyolab.com/article/143098) tolerate
  personal, non-commercial use, without giving any right, and ask for the notice in
  `NOTICE.md`. They say nothing of an application that only reads the network, and
  forbid unofficial plugins. So: free, no donations in exchange for features, no
  HoYoverse logo, and nothing that suggests an official product. This is a reading of
  their rules, not legal advice.

## Images

Done. The executable is lighter, and Aaru does not distribute HoYoverse's artwork.
This gives no right to the images: it remains tolerated use.

- Each image is downloaded from gi.yatta.moe the first time it is shown, then kept in
  `%LOCALAPPDATA%\Aaru\cache\images` (`~/.cache/Aaru/images` on Linux), installed or not. The
  maintainer's choice: nobody downloads the 310 MB of the full set,
  and the site sees about the same as for a visit.
- The requests carry no identifier. The site sees an IP address and which images are
  asked for, which often means the player's characters: `guide/data.md` says so, and a
  switch in the Third-party services settings turns the downloads off.
- Aaru works without images, and tries again later when the site does not answer.
- Aaru runs as administrator, so nothing from the site is kept as received: HTTPS only,
  no redirect, a limited size, names taken from a list built into Aaru, and every image is
  decoded then written again. There is no list of hashes: it would need a new version
  each time the site replaces a file.
- The game's own files also hold these images. Set aside by the maintainer: reading that folder
  could look suspicious to the anti-cheat.

## Installer

Asked for by the maintainer: light, and nothing like the usual assistants. There is no other
program: `aaru-<version>-setup.exe` is `aaru.exe` itself, as in the archive.
`crates/aaru/src/setup.rs` decides and does, `crates/aaru/src/view/setup.rs` is the window.

- An official build opened outside its folder offers to copy itself to
  `C:\Program Files\Aaru`, or to an `Aaru` folder inside the one that is chosen. Other builds
  only offer it with `--install`, or from the General settings.
- On Linux, the same window copies Aaru to `~/.local/share/Aaru`, from the usual archive. The
  differences are in [dev/linux.md](dev/linux.md).
- **Open without installing** is remembered for that very file, in
  `%LOCALAPPDATA%\Aaru\state\not-installed.txt` (`~/.local/state/Aaru/not-installed.txt` on Linux).
- Installing adds a shortcut to the Start menu, one to the desktop when asked, and a line in
  Windows' installed apps, which starts `aaru.exe --uninstall`, as does the button at the end
  of the General settings. The `licenses.txt` beside the program comes from `AARU_LICENSES`, given by the workflow when building.
- If an older Aaru is installed, it is replaced; if it is as recent, it opens.
  With the same version, another button replaces it, for our trial builds.
- **Updates** did not change: Aaru runs as administrator, so it can replace itself there too.
  It still takes them from the archive, so its name must not change.
- **Data** stays in `%LOCALAPPDATA%\Aaru\data`, and the settings in `%APPDATA%\Aaru`, installed or
  not. Uninstalling only deletes them when the box is ticked, after a second question. The game's
  images are not data: they are in the user's cache (`setup::images`), and uninstalling always
  deletes them. An installed Aaru that kept them beside its program moves them there
  (`setup::follow_images`).
- **Uninstalling closes Aaru**: it is asked to quit as with its own button, through
  `crates/aaru/src/instance.rs`, then stopped if it is still there after 10 s. Installing or
  replacing only says that Aaru is open: closing it could lose a session of the game.
- **After an update** of an Aaru that is not installed, its next launch offers to install it,
  unless "Open without installing" was already clicked there.
- Only the files that Aaru wrote are removed, never a whole folder. Windows does not delete a
  running program: `aaru.exe` changes its name, and a command deletes it once closed.
- On Windows, opening Aaru with the computer is only offered from `Program Files`.
- `windows.yml` installs and removes it for real on its own Windows. To see the window
  anywhere, with nothing done: a `driver` build with `--install`, `--install known`,
  `--install replace`, `--install open` or `--uninstall`.

## Contributors

For later, wanted by the maintainer: every contributor signs their commits with GPG. A ruleset
on `main` can require it. Before turning it on, look at the commits made by Claude from
the cloud, and at how pull requests are merged, so that they are not refused.

## Signing

Two different things:

1. **The signature of updates** protects users from a tampered file. Aaru checks it
   itself, it is free, and it is not optional.
2. **The Windows certificate** gives the publisher's name instead of "Unknown
   publisher". It does not remove the SmartScreen warning at once, not even the
   expensive EV ones since 2024: the reputation builds up with downloads.

| Certificate | Price | For Aaru |
|---|---|---|
| [SignPath Foundation](https://signpath.org/terms) | free | Open source projects only, already released and known, built by CI, without proprietary parts: another reason not to ship the images. The publisher shown is SignPath Foundation |
| [Certum Open Source](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | 49 € | For individuals. Shows the person's real name. Out of stock when checked |
| Microsoft's [Artifact Signing](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | about $10 a month | In France, for organizations only, not individuals |
| Usual certificate (OV) | $150 to $300 a year | For anyone |

Prices read on 2026-12-27. The maintainer's decision that day: no certificate for now. The
first versions are published unsigned, with their hash, and the question comes back
once Aaru has some users. The signature of updates is separate, see below.

The properties of `aaru.exe` give its name, version, license and the HoYoverse notice:
`crates/aaru/aaru.rc`, filled in by `crates/aaru/build.rs`.

### What GitHub signs by itself

Read in GitHub's documentation on 2026-12-27. Both are free, without a key to keep, but
only prove something to whoever checks them:

- [Artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations):
  which workflow and commit an archive was built from. `release.yml` makes one once the
  repository is public: they need an Enterprise plan before that. To check one:
  `gh attestation verify <archive> --repo JiveOff/aaru`.
- [Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases):
  once published, the files and the tag can no longer change, and GitHub signs the
  list. To turn on in the repository's settings before the first release.

They reveal a file changed after the build, or hosted elsewhere. They do **not** protect
from someone who controls the GitHub account: that person can publish a new, malicious
version, and GitHub signs it like any other. A key kept in GitHub's secrets has the same
weakness, since a workflow can use it. Only a key kept outside GitHub covers that case.

## Announcements

Asked for by the maintainer: a line above the page, for example when a new version of the game is
out and Aaru is not ready. Built in `crates/aaru-core/src/online/announcements.rs` and `crates/aaru/src/view/notice.rs`.

- To publish one, open
  [this blank issue](https://github.com/JiveOff/aaru/issues/new?template=BLANK_ISSUE&labels=announcement&body=%23%23%23%20French%0A%0A%0A%0A%23%23%23%20Fixed%20in%20Aaru%0A%0A%0A%0A%23%23%23%20Details%0A%0A):
  the title is the text in English, in 240 characters at most, and the label `announcement` must
  be there. Keep the three headings: Aaru reads "French" (one line) and "Fixed in Aaru" by their
  name, and an empty one is left out. To take it down, close the issue. Aaru looks at launch,
  then every 10 minutes.
- It is not a form in `.github/ISSUE_TEMPLATE`: GitHub shows those to everyone, and only the
  blank issue is kept for the maintainers.
- "Fixed in Aaru" hides it from those who have that version, while the others still see it.
- Aaru only reads issues opened by the maintainer's account, compared by its number. The label is
  not proof: whoever can write to the repository can set it. The text is shown as plain
  text, and "Read more" goes to an address that Aaru builds from the issue's number.
- When GitHub does not answer, nothing changes on screen.
- Without an announcement, Aaru still says so when the game is newer than the version in
  `config/protocol.toml`. It reads the game's version from its login, recognised by its shape.
  Tested on a made-up message only, not on a real login yet.

## Automatic update

Asked for by the maintainer: Aaru updates itself from GitHub's releases.

Built, in `crates/aaru-core/src/online/updates.rs`, `Stats::look_for_updates` and `crates/aaru/src/restart.rs`:

1. At launch, then every 5 minutes while it runs, Aaru asks
   `GET https://api.github.com/repos/<owner>/<repo>/releases/latest`. No account, no
   identifier, not even the version of this copy. Any failure is silent. A
   switch in the Third-party services settings turns it off.
   How often is in `crates/aaru-core/src/online/github.rs`, shared with the announcements (every 10 minutes).
   Without an account, GitHub answers 60 requests an hour to one address: a running Aaru
   makes 18. The wait doubles after a failure, up to an hour. A refusal (403 or 429) stops
   both for an hour, and with fewer than 20 answers left the announcements slow down to
   one an hour. An `ETag` would not help: GitHub only leaves unchanged answers out of the
   count for requests with an account.
   When the API refuses or does not answer, the version is read in the address that
   `https://github.com/<owner>/<repo>/releases/latest` sends to, which has no such count, and
   the archive's signature file tells whether this system has it. The notes and the
   announcements have no second way.
2. With a higher version, an orange dot shows at the bottom left. Nothing more happens
   without a click. The release must hold the archive of this system: one that came
   without its Linux version is not offered on Linux.
3. On click, Aaru downloads the archive and its signature, and checks it with the public
   key built in (`keys/release-key.pgp`). The version is part of what is signed: the name
   of the folder in the archive. An old archive cannot be passed off as a new one.
4. The running `aaru.exe` becomes `aaru.old.exe` and the new one takes its place, since
   Windows allows renaming a running program but not overwriting it. The old one is
   deleted at the next launch. Another program that holds the new file, such as an antivirus
   reading it, makes Windows refuse the rename: Aaru tries again for 30 seconds. Up to 0.1.6
   it gave up at once, and left `aaru.new.exe` beside the old version. On Linux, the new `aaru` takes the place of the other at
   once, then asks for the right to capture, which belongs to one file.
5. Aaru starts again by itself if Genshin is closed. Otherwise it says so, and the new
   version is used from the next launch.

After any failure, a click opens the release in the browser instead.
On Linux, an Aaru installed by a package manager or Flatpak stops at step 2: see
[dev/linux.md](dev/linux.md).
When the signature is missing or wrong, Aaru says so, and opens nothing.

**The key is the maintainer's GPG key**, the one that signs the commits, kept on a YubiKey. It
never leaves the device and GitHub does not have it, so a stolen GitHub account cannot
push a program to installed copies.

- The signature was checked against a real one of this key (a commit), and against
  archives signed by a throwaway key (`crates/aaru-core/tests/update/`).
- Tried for real on 2026-12-28, from 0.1.0 to 0.1.1 on the maintainer's PC: one click, and Aaru
  started again on the new version. Not tried: an update while Genshin is open.
- **A second YubiKey holds the same key**, checked on 2026-12-28 by signing with it: losing
  one does not end the updates. Losing both would: installed copies could no longer be
  updated by themselves. If `gpg` asks for the other one, plug one in and run
  `gpg-connect-agent "scd serialno" "learn --force" /bye`.
- To change keys, publish a version signed with the old one that contains the new one.

Constraints:

- **Signature, not just HTTPS.** Aaru runs as administrator: whoever could replace
  a release would get administrator rights on every PC. The private key stays with
  the maintainer, never in GitHub's secrets, and signs the draft before it is published.
- **Never while Genshin is open.** The capture must start before the game logs in,
  so restarting Aaru mid-session loses the session.
- **Never a downgrade**, and keep `%APPDATA%\Aaru` and `%LOCALAPPDATA%\Aaru` readable: a new
  version that changes the files must be able to read the old ones, also those of the older
  layout, where everything was in `%APPDATA%\Aaru`.

After a game update, `config/protocol.toml` is sometimes the only change. Aaru already
reads a newer copy from `%APPDATA%\Aaru\protocol.toml`: the updater could fetch that
signed file alone, without replacing the program or waiting for a full release.

## Links for older versions

After the move of January 2027, an older Aaru would find no account. So each launch of the new one
puts links in the old folder (`%APPDATA%\Aaru`, `~/.config/Aaru`), in
`crates/aaru/src/folders/links.rs`:

- `<UID>` leads to `accounts/<UID>`, with a junction on Windows: unlike a symbolic link, it needs no
  right. An account first played in the older Aaru is moved to the others at the next launch.
- On Linux, `aaru.sock` leads to the socket in use while Aaru is open: two that are open would
  write the same accounts. On Windows, both versions already use the same name. It is the `Link` of
  `crates/aaru/src/instance.rs`, which goes at the same time.
- An account deleted in the older Aaru only loses its link, and comes back. The older one downloads
  the images again, and on Linux it does not find the keys for Teyvat.me.

**They go in the first version published after the next update of the game, the one that follows
7.3.** In that version:

1. Nothing makes the links any more, and a launch deletes those that `is_ours` recognises. An older
   Aaru then shows no account, and saves new ones apart.
2. `#![cfg_attr(windows, feature(junction_point))]` goes from `main.rs`: it is there for them only.
3. `is_ours` stays as long as the migration, which must not take the links of someone who skipped
   that version for data. The migration itself stays: anyone can update from 0.1.6 at any time.

## What is left

Apply to SignPath, once Aaru is known.
