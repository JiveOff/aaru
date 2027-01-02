# Your data

[All pages](README.md)

Aaru has no server, no account and no telemetry. What it knows about you is stored on
your PC: your settings in `%APPDATA%\Aaru`, and the rest in the folders of `%LOCALAPPDATA%\Aaru`:

- `data`: your accounts, fights and wishes.
- `state`: small notes that Aaru keeps for itself.
- `cache`: what can be downloaded again, such as the game's images.

On Linux, these are the folders, unless your system's `XDG_*` variables say otherwise:

- `~/.config/Aaru`: your settings.
- `~/.local/share/Aaru`: your accounts, fights and wishes, and the keys for Teyvat.me. An installed
  Aaru is there too.
- `~/.local/state/Aaru`: small notes that Aaru keeps for itself.
- `~/.cache/Aaru`: what can be downloaded again, such as the game's images.

Only this goes out:

| What | To | When |
|---|---|---|
| The activity you chose to show | Discord, through the application on your PC | While you play. Can be turned off |
| Requests for your wishes, and for the history of your primogems, crystals and resin, with the key the game got for it | HoYoverse's own service | When you ask for it in the menu of the Wishes page, and when you open Feedback or the wish history in game. The second can be turned off. Aaru never saves the key |
| Requests for the game's images and the descriptions of talents | [gi.yatta.moe](https://gi.yatta.moe), a fan site | When they are shown. Can be turned off |
| Requests for the images of the official map, its lists of points, its place names, the plans of its underground floors, its recommended routes, and what players wrote about a point, with its picture if you ask to see it | HoYoverse's sites | When you open the Map page, show a kind of points or a route, click a point or a chest, see the question about nearby chests on the welcome screens, or show the map in the overlay. Turned off with the previous one |
| A request for the name and the cover of a Miliastra Wonderland stage, with its number and your server | HoYoLAB, HoYoverse's site | Each time you enter a stage. Can be turned off |
| Requests for the routes made by players: lists, what you search, what your goals need, the routes you open, and the points they go through | [Qiqi's Notebook](https://qiqis-notebook.com), a fan site whose team agreed | When you choose "By players" in the Routes tab. Can be turned off |
| A request for Aaru's latest version | GitHub | At launch, then every 5 minutes. Can be turned off |
| A request for the notes of Aaru's versions | GitHub | At launch after an update, until you close the window that shows them, and when you open Release notes in the settings. Turned off with the previous one, unless you click to load them |
| A request for the announcements about Aaru | GitHub | At launch, then every 10 minutes. Can be turned off |
| The download of a new version | GitHub | Only when you click the orange dot |
| Your UID and the parts of your account you chose, with your import key | [Teyvat.me](https://teyvat.me), a fan site | Only if you turn it on. Each time you log into the game, when you click Send now, and as your account changes if you turn on the live sync |
| The chests you open in game and those you pass by still closed, with their place, the time you opened them, your UID and your import key | [Teyvat.me](https://teyvat.me) | With your account, each time you open one. Can be turned off alone. What you mark by hand never goes |
| A token that you made on Teyvat.me, to read the points marked on its map | [Teyvat.me](https://teyvat.me) | When you paste it in "Import my points". It can read your whole account there: Aaru uses it once, then forgets it. If you choose to keep the points up to date, off by default, Aaru keeps it, and asks every 5 minutes while you play, every 30 without the game |

Some settings, off by default, ask another site: each one names it.

Like any site you visit, these see your IP address and what is asked for, which often
tells gi.yatta.moe which characters you have, and HoYoverse which part of the map you
look at.

The import key for Teyvat.me, and its token if you have your points kept up to date, are kept by
Windows, in its Credential Manager, and not with your settings. On Linux, they are in files that
only you can read. Turning the points off forgets the token. Teyvat.me counts your chests in the
figures of all its players, without your name, unless you turn that off there. What was sent stays on the site
when you turn this off: it is deleted there.

Tools are on by default, in Settings, Tools, and get nothing until you accept them there or give
them the key. A program or a web site can still find out that Aaru is open, and ask. With the key,
programs on your PC can follow your game, and read your
fights and your account: characters and what they wear, items, wishes, achievements,
exploration. Never your UID nor your nickname. Only give it to tools you trust.

A tool that asks for access gets a key of its own once you accept. Its name is what it says of
itself, which Aaru cannot check. For a web site, Aaru also shows its address, which is sure, and
the key works nowhere else. A site you accept can send what it reads over the Internet.
Each of these tools can recognise your Aaru by an identity made for it alone, which says nothing of
you, and two tools cannot compare theirs. The secret behind it is kept like the key for Teyvat.me.
