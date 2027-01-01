# Installing Aaru

[All pages](README.md)

## Install it or not

Both work, with the same features except opening with the computer, and the same data. You
can install later, in Settings > General.

**We suggest installing it.** Aaru needs administrator rights each time it reads the game's
traffic, and a program with such rights is better kept out of the Downloads folder, where
any other program can change it. `Program Files`, where Aaru goes unless you choose another
folder, can only be changed by an administrator. Aaru then opens from the Start menu.

**Without installing**, you can also take the file ending in `windows-x64.zip`: unzip it
where you want to keep Aaru, open `aaru.exe`, and choose **Open without installing**.

**To remove it**, use Uninstall in Windows' list of installed apps, or in Aaru's settings.
Your fights and wishes stay on your PC, unless you tick the box to delete them too. Without
an installation, delete the file, and the folders `%APPDATA%\Aaru` and `%LOCALAPPDATA%\aaru-data`
for your settings and your data.

**On Linux**, there is an experimental version: the file ending in
`linux-x64.tar.gz`, when the version has one. It can install itself too: its
[guide](../linux.md) is inside.

Something does not work, or a fight looks wrong?
[Open an issue](https://github.com/JiveOff/aaru/issues/new/choose), with a screenshot, or ask on
[our Discord](https://discord.gg/SxcxNnhSnj).

## Check a download

Each version comes with two proofs that nobody else can make. Both are checked on the file
you downloaded, before opening it, with its version in place of `x.y.z`. For the archives,
put their name in place of the installer's:

- **Signed by its author.** Download the `.asc` file of the same name too, then, with
  [GnuPG](https://gnupg.org):

  ```
  curl -L https://github.com/JiveOff.gpg | gpg --import
  gpg --verify aaru-x.y.z-setup.exe.asc aaru-x.y.z-setup.exe
  ```

  It must say "Good signature", with the fingerprint
  `5618 D814 2A9C 85A8 9BE0 072B 2AE3 B4CF A240 6B91`. A warning that the key is not
  certified is normal: GnuPG does not know its owner.
- **Built from this source code**, by GitHub, with [GitHub CLI](https://cli.github.com):

  ```
  gh attestation verify aaru-x.y.z-setup.exe --repo JiveOff/aaru
  ```

An Aaru that shows "Unofficial build" at the bottom left was built by someone else, or by
you. Its absence proves nothing, as anyone can change the code: only the checks above do.
