# Beyond the window

[All pages](README.md)

## Discord and other tools

- **Discord presence**: show where you are, how much of it you explored, who you play,
  your server and even your DPS. You choose what goes on each line, or turn it all off. Aaru
  reconnects by itself when Discord restarts.
- **A local WebSocket** for your own overlays, web pages and scripts:
  each hit, reaction, buff, wish or achievement as it happens. See
  [its documentation](../websocket.md). The same port answers over
  [HTTP](../http.md) for the current state, past fights and your account.
  A tool can ask for access by itself: Aaru shows who asks and a code to compare, you accept or
  refuse, and you can take it back later in Settings, Tools. That page also turns it all off.
- **Your account on [Teyvat.me](https://teyvat.me)**, off by default: a fan site that follows
  an account over time. With an import key that you make there, Aaru sends the parts you
  choose each time you log into the game, or as they change with the live sync, and the chests
  as you open them. The other way, it can keep the points you marked by hand on its map up to date
  in Aaru; the site does not give the chests recorded by its own app, Teyvat.me Capture. This is
  a first try.

## Always there

- **In the background**: Aaru can stay in the notification area once its window is closed.
  Its icon turns red during a fight. It can also open there with the computer, to be ready
  before the game: on Windows, once it is installed in `Program Files`. Both are off by
  default.
- **A notification before a loss**, off by default, on Windows and Linux: three days before
  the details of fights, or primogems and wishes that Aaru has not read yet, are gone for good.
  Once each time, without sound, and never while the game is open. Aaru has to be running.
- **New versions**: a dot at the bottom left tells you when one is out, and a click
  installs it. Aaru checks that it is signed by its author first, then shows what is new.
- **Announcements**: a line at the top of the window when something is wrong, for example
  after a game update.
