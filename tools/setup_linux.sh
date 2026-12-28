#!/usr/bin/env bash
# Lets Aaru read the network, and adds it to the applications menu with its icon.
# `setup.sh` in the Linux archive. Run it again after moving the folder.
set -euo pipefail

if [[ $EUID -eq 0 ]]; then
  echo "Run it as yourself, without sudo: it asks for your password when needed." >&2
  exit 1
fi
folder=$(cd "$(dirname "$0")" && pwd -P)
# These mean something else in a menu entry.
if [[ $folder == *[\"\`\$\\%]* ]]; then
  echo "Move Aaru to a folder without \" \` \$ \\ or % in its path: $folder" >&2
  exit 1
fi

echo "Letting Aaru read the network:"
echo "  sudo setcap cap_net_raw=ep '$folder/aaru'"
sudo setcap cap_net_raw=ep "$folder/aaru"

data=${XDG_DATA_HOME:-$HOME/.local/share}
icons=$data/icons/hicolor/scalable/apps
mkdir -p "$data/applications" "$icons"
cp "$folder/aaru.svg" "$icons/aaru.svg"
# The name of the file is how Wayland finds the icon of the window: see `app_id`.
cat > "$data/applications/aaru.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Aaru
Comment=Combat statistics for Genshin Impact
Comment[fr]=Statistiques de combat pour Genshin Impact
Exec="$folder/aaru"
Icon=aaru
Categories=Game;Utility;
StartupWMClass=aaru
EOF
# Plasma does not see a new folder of icons until it restarts, unless it is told.
if command -v dbus-send > /dev/null; then
  dbus-send --session --type=signal /KIconLoader org.kde.KIconLoader.iconChanged int32:0 || true
fi
echo "Done: open Aaru from the applications menu, before the game."
