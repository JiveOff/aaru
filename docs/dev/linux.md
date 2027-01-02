# Linux version

The experimental version. For testers: [docs/linux.md](../linux.md).

An experimental version, for testers (`docs/linux.md`, which goes in
the archive). On 2026-12-28, its first tester read real fights, Discord and wishes with 0.1.2
(CachyOS, Plasma, Proton-CachyOS). A release gets its x86-64 archive, made by `tools/pack_linux.sh` on
Ubuntu 22.04 to suit older systems. The ARM one stays with the run of `linux.yml`.

- The capture is a packet socket (`AF_PACKET`) rather than libpcap, whose file name differs
  between distributions. In `SOCK_DGRAM` mode, the kernel removes the header of every kind
  of interface, so VPN tunnels need nothing special, and one socket hears them all.
- The folders follow the [XDG rules](https://specifications.freedesktop.org/basedir/latest/)
  (`crates/aaru/src/folders.rs`): settings in `~/.config/Aaru`, account data and the keys in
  `~/.local/share/Aaru`, state in `~/.local/state/Aaru`, images and other downloads in
  `~/.cache/Aaru`, and the socket of the running Aaru in `$XDG_RUNTIME_DIR/Aaru`, or in the state
  folder without it. An empty or relative `XDG_*` variable counts as unset.
- While it runs, Aaru holds a lock on `~/.local/share/Aaru`, or on `~/.config/Aaru` as long as
  that one is in use, without any file for it. Until it has settled which one, it holds the old one
  too. See "One Aaru at a time" in [interface.md](interface.md).
- The folders for the settings and the data are created with mode `0700`. An existing one keeps its
  own, as the rules ask.
- The program is installed in `~/.local/share/Aaru` by default, beside the data. Installing leaves
  there what has a name that Aaru stores (`folders::is_stored`). Uninstalling deletes the data by
  these names while the program is there, never the whole folder. A new name must go in that list.
- `cap_net_raw`, given with `setcap`, is dropped once the socket is open, before any other
  thread starts: `capture::prepare` must stay first in `main`.
  The socket's filter is locked: the ports cannot change once it is open.
- A right belongs to one file, and no archive can carry it: each version needs the password
  once. `crates/aaru/src/desktop.rs` asks for it with `pkexec`, which shows the desktop's own window,
  then writes the menu entry and starts Aaru again. Without `pkexec` or a password window,
  the screen shows the `setcap` command.
- Installing (`crates/aaru/src/setup/linux.rs`, see [releases.md](../releases.md#installer)): a copy in
  the user's own folders, so without any right, then `pkexec` from the same window, since a
  copy loses the right to capture. The menu entry says that Aaru is installed, where and which
  version (`X-Aaru-Version`); an Aaru used from its archive writes the same entry without it.
  If the entry is lost, the usual folder is looked at, and the entry written again.
  Opening with the computer follows to the installed one.
  Tried on 2026-12-29 in Xvfb as an ordinary user, by clicking: install, first start,
  uninstall. The password window was a stand-in, so not tried on a real desktop.
- An update takes the program's place in one move (`updates::install`): Linux keeps the
  running one until it closes, so there is no `aaru.old`. The new file has lost the right
  to capture, on purpose. A version without a Linux archive is not offered here.
  Tried on 2026-12-29 in Xvfb: a build marked 0.1.2 installed the published 0.1.3 with its
  real signature, started again on it, and showed what is new. Then with a stand-in for the
  game open: it waits. Not tried: the password after a real update.
- An Aaru in `/usr` (not `/usr/local`), `/nix/store`, `/gnu/store`, in `/opt` when it belongs to root,
  or in a Flatpak was installed by something else (`crates/aaru/src/packager.rs`). It still looks for
  updates, but the orange dot only says to use the package manager, and a click opens the release
  notes. Aaru does not offer to install itself either, nor to uninstall itself. The place tells, so a
  package can hold the published program as it is. No package exists yet: only the choice is tested.
- The game's environment would tell its Wine prefix, but it is read from its memory. Instead,
  `crates/aaru-core/src/wishes/wish_log/wine.rs` looks at which folders Wine's own server (`wineserver`) has open,
  then in the known folders of launchers.
- The overlay (`crates/aaru/src/overlay/linux.rs`) has two ways, chosen at launch. With layer-shell
  (KDE, Hyprland, Sway…), it is a layer over the whole screen, with the game's place drawn
  inside. On X11, it is a window over the game's, whose input shape is emptied from our own
  connection, since GPUI cannot do it. GNOME has no layer-shell: all of Aaru becomes an X11
  application there when the overlay is on at launch, hence the "closed and opened again" of
  the settings.
- Without a compositor (i3, Openbox…), X11 shows a transparent window as a black one. The
  overlay's is then cut to what it draws: each box tells where it is while it is painted
  (`overlay/cut.rs`), and `Follower::cut` gives these places to the X server. A border alone is not
  kept, such as the circle around the character. GPUI stops drawing a window that is wholly hidden,
  so one pixel always stays, in the game's top left corner. The compositor is looked for every 2
  seconds: it may start after the game.
- `overlay/x11.rs` finds the game: Wine's windows are X11 ones, on Wayland too, and the X
  server says which is in front, where, and which process opened it. It connects only while
  the overlay is wanted and the game open. On Wayland, places are passed as shares of a
  screen, found by its name, because Xwayland may count in other pixels than the desktop.
- The window exists only while the game is in front: a layer cannot be hidden.
- Not seen: a game that Wine shows with its Wayland driver, or inside gamescope.
- Tried on 2026-12-28 in KWin 5.27, Sway 1.9 (two screens, scale 1.5, full screen), Mutter
  46 and Openbox with picom, each nested in Xvfb, without a graphics card. Then
  in a CachyOS virtual machine with Plasma 6 (KWin 6.8, scales 100 to 150 %): no defect,
  except that the panel goes over the task bar when the game's window is partly behind it.
- Tried on 2027-01-02 in i3 4.23 on Xvfb, over a stand-in, in a tile and in full screen: without a
  compositor, with picom, and with picom started then stopped while the game is open. Clicks go
  through the panels. Not tried: a real graphics card without a compositor, nor what it costs the
  game in full screen.
- On 2026-12-29, the first tester saw the overlay work over the real game with 0.1.3 (Plasma
  on Wayland), and wishes be read without `WINEPREFIX`.
