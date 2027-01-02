# Build from source

On Windows, with [Rust](https://rustup.rs), [Python](https://www.python.org) 3.11 or later,
Git, and the Windows SDK, which has the shader compiler `fxc.exe`:

```
git clone https://github.com/JiveOff/aaru
cd aaru
python tools/update.py
cargo build --release --locked -p aaru
```

The second to last command gathers the names and figures of the game, which are not in this
repository: it takes about 90 seconds, and is only needed again when the compiler says so.

The application is then `target\release\aaru.exe`, and says "Unofficial build". The right
version of Rust is installed by itself.

This copy does not ask for administrator rights by itself: start it as administrator, or
make it ask, like the published one:

```
powershell -ExecutionPolicy Bypass -File tools\ask_admin.ps1 target\release\aaru.exe
```

To work on Aaru, start with [CONTRIBUTING.md](../CONTRIBUTING.md), then [docs/HANDOFF.md](HANDOFF.md).
