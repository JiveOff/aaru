# Aaru on Linux: experimental version

This version is **experimental**. A first player used it with the real game on CachyOS
(KDE Plasma on Wayland, Proton-CachyOS, AMD card): the login, fights, Discord, wishes, the
overlay and a second session of the game all worked. On Ubuntu 22.04, Debian 13, Fedora 45 and Arch, it
was only tried with made-up packets.

Everything is there, updates included: an orange dot at the bottom left tells that a newer
version is out, and a click installs it. Versions up to 0.1.3 do not have it: replace them
by hand once, with the archive of a later one.

If a package of your distribution or Flatpak installed Aaru, the dot only tells that there is a
newer version: update it there, like your other programs. It may take a while to come.

## What you need

- A 64-bit PC (x86-64) with a distribution from 2022 or later: Ubuntu 22.04, Debian 12,
  Mint 21, Fedora, Arch, openSUSE Tumbleweed…
- KDE Plasma, GNOME or another desktop, on Wayland or X11, with a working Vulkan driver.
- Genshin Impact already running on this computer, with any launcher (TwinTail, Heroic, Lutris, An
  Anime Game Launcher, Steam…).

There is no libpcap or other library to install for the capture. If Aaru does not open, a
terminal shows what is missing. These are nearly always there already:

| Distribution | Command |
|---|---|
| Ubuntu, Debian, Mint | `sudo apt install libcap2-bin libxkbcommon-x11-0 libvulkan1 mesa-vulkan-drivers` |
| Fedora | `sudo dnf install libcap libxkbcommon-x11 vulkan-loader mesa-vulkan-drivers` |
| Arch, CachyOS, Manjaro | `sudo pacman -S --needed libcap libxkbcommon-x11 vulkan-icd-loader` |
| openSUSE | `sudo zypper install libcap-progs libxkbcommon-x11-0 libvulkan1` |

With an NVIDIA card, its own driver brings Vulkan.

## Start it

1. Extract the archive anywhere. Only take it from
   [the releases](https://github.com/JiveOff/aaru/releases): the README tells how to
   [check a download](https://github.com/JiveOff/aaru#check-a-download).
2. **Close Genshin**, then open `aaru`. Never with `sudo`.

3. Click **Install**, and give your password to the window of your desktop. Aaru goes in
   `~/.local/share/Aaru`, or in the folder that you choose, and in the applications menu. You
   can then delete what you extracted. After each update, Aaru asks for the password once
   more, with the **Allow** button.

   To leave Aaru where it is, click **Open without installing**, then **Allow**.

   If your desktop has no window for the password, Aaru shows a command to run in a terminal
   instead: `sudo setcap cap_net_raw=ep`, followed by the path of the program.

   On some systems, such as CachyOS, closing the password window counts as a wrong password:
   after three, even the right one is refused for a few minutes.

4. Wait for "Ready", start the game and enter the world.

This right only lets a program read the computer's network traffic. Aaru uses it to open
one capture, limited to the two ports of Genshin, then gives it up. To take it back:
`sudo setcap -r` with the path of the program, or uninstall Aaru.

## What to try

- Aaru says "Genshin is open" when the game starts, then shows your characters after the
  login.
- A fight appears, with its damage.
- Your zone appears on Discord, if you use it.
- The overlay, once turned on in Settings > Overlay and streaming: it follows the game's
  window, clicks go through it, and it leaves when another window is in front.
- The wishes, after opening the wish history in game. Update them while the game is open:
  Aaru then finds its folder, wherever your launcher put it. If it still does not, start
  Aaru with the folder of your prefix: `WINEPREFIX=/path/to/prefix ./aaru`.
- Closing the game, then opening it again.

## Discord shows Genshin instead of Aaru

Discord may show the game that it detects by itself. In its settings, under **Registered
Games**, turn off the detection of Genshin Impact. The first player also had to add Aaru
there, with "Add it!", while it was open.

## The overlay

It works over the real game for the first player, on KDE Plasma with Wayland. On the other
desktops, it was only tried over a stand-in for the game.

- **KDE Plasma, Hyprland, Sway, COSMIC** and the other Wayland desktops with "layer-shell":
  nothing to do.
- **GNOME on Wayland**: close Aaru and open it again after turning the overlay on. Aaru then
  runs through Xwayland, and may look slightly blurry on a screen with fractional scaling.
- **X11**: nothing to do. Without a compositor, as in i3 on its own, the panels are on black
  instead of letting the game show through, and the thin circle around the character is not drawn.
  With one, such as picom, the overlay looks as it does elsewhere.

The game must be an X11 window, as Wine and Proton make by default. With Wine's Wayland
driver (`PROTON_ENABLE_WAYLAND=1`) or inside gamescope, Aaru cannot tell where the game is,
and shows no overlay.

## In the background

Two settings, in Settings > General, leave Aaru in the notification area once its window is
closed, and open it there when you log in. They work as they are on KDE Plasma. GNOME has no
such area without the AppIndicator extension (Ubuntu comes with it): closing the window then
quits Aaru, and its window shows when you log in. A bare window manager may ignore the file
that opens Aaru, `~/.config/autostart/aaru.desktop`.

After an update, Aaru opens its window at login to ask for its right again.

## Tell us

Use Aaru as you like. If something is wrong, or if it all works, tell us on
[GitHub](https://github.com/JiveOff/aaru/issues/new/choose). Before closing Aaru, open
Settings > Help and click Copy next to "Diagnostic information", then
paste it in the form. If Aaru does not open, start it in a terminal and give what it says.

That text holds the versions of Aaru and of your system, your graphics card, and counts
such as "Messages read: 1520". It has nothing about your account, and Aaru never sends it.
**Hide your UID and nickname on pictures**, and never send the files of
`~/.local/share/Aaru` nor of `~/.config/Aaru`: they hold your characters, your wishes and
your keys.

## Good to know

- HoYoverse does not support Genshin Impact on Linux, and its updates sometimes break it
  there. Aaru changes nothing to that. It only listens to the network: it never touches the
  game, its files or its memory.
- With a VPN or not, Aaru reads the traffic of every network connection of the computer.
- The folders for your settings and your data are closed to the other users of the computer. Those
  made by an older version stay as they were: close them with
  `chmod 700 ~/.config/Aaru ~/.local/share/Aaru`.
- To remove it: **Uninstall**, in Settings > General, or with a right click on Aaru in the
  applications menu. It keeps your settings, in `~/.config/Aaru`, and your data, in
  `~/.local/share/Aaru`, unless you tick the box. Do not delete that folder by hand to remove
  the program: it also holds your characters, your wishes and your keys. If you did not install
  Aaru, delete its folder, `~/.config/Aaru`, `~/.local/share/Aaru`, `~/.local/state/Aaru`, `~/.cache/Aaru`,
  `~/.config/autostart/aaru.desktop`, and in `~/.local/share` the files
  `applications/aaru.desktop` and `icons/hicolor/scalable/apps/aaru.svg`.
