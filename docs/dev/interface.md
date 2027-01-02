# Window and overlay

Keyboard, animations, first launch, overlay, and Aaru without its window.

## Keyboard and screen readers

- What acts on a click is a `press(id, name)` (`crates/aaru/src/view/press.rs`), never a `div` with
  `on_click`: Tab reaches it, Enter and Space press it, a ring shows where the focus is.
  `name` is what screen readers say: they do not see plain strings. The driver's `find`
  and `click label:"..."` see the same names.
- `press_if` is for what is not always clickable.
- A `Switch` needs its `accessibility_label`.
- Escape closes what is open over a page: `Stats::step_back`. Menus and the search box
  close by themselves first.

## Font

Inter everywhere, on Windows and Linux, in the overlay and on its page for OBS. Its files are in the executable: `crates/aaru-core/src/fonts.rs`, given to GPUI by
`theme::apply`. `crates/aaru-core/src/fonts/make.py` makes them: letters of European languages only, the system
draws the others, and all digits as wide as each other, so no feature has to be asked for.
Four weights: 400, 500, 600 and 700. For another one, add its file. They have no hinting.

## Buttons

A `Button` takes one of four looks, from `crates/aaru/src/view/look.rs`, and never another variant or
size of the library (rule of the maintainer, 2026-12-29: the settings had three kinds side by side):

- `quiet()`, **in a bar at the top of a page**: very subtle, no border, no background until the
  mouse is over it, like "Save as GOOD". Also a line at the edge of the window (a notice, the
  bottom of the loading screen) and every icon without words.
- `framed()`, **everywhere else in a page**, the settings and dialogs included: the normal button,
  a thin border on a grey barely above the background, for the window to stay black and sober,
  like Linear.
- `main()`: yellow, only for what a screen waits for: starting a training, allowing the capture.
  Never in a bar, never two at once.
- `risky()`: red, only to confirm what cannot be undone. The button that asks for it is `framed()`.

All have the same size, icons alone included: the maintainer found the small ones hard to click
(2026-12-29). Never `.small()` nor `.xsmall()`. What can stand beside a button (an address,
`choices`, a `chip`) has the same height and corners, `CONTROL` and `CORNER`: a pixel more is seen.

In the settings, a button also has an icon, unless it only answers a question. A choice among
several is a `chip`, inside `choices`. The installer and the first launch have their own buttons.

## Windows over the page

The export of the account and the news of an update use `crates/aaru/src/view/dialog.rs`, and so should
any other. One margin all around, 24 px (the maintainer found them too narrow on the sides,
2026-12-29): title, text, highlighted rows and buttons start and end on the same two lines. The
bar of what scrolls goes in the margin, see `dialog_scroll`.

## Order of the characters

Characters page and To do: the lent ones in the team and the team first, then the order chosen
next to "Everyone else" (`characters_by` in the settings, `Character::sort_key`). By default the
newest first, as on the game's Characters screen. The releases come from `sortFactor`, in the game's archive: the
IDs do not follow them. The Traveler has none, and counts as the oldest.

## Animations

- GPUI already draws with the graphics card, but places everything on whole
  pixels. A slow movement therefore goes in visible steps, at any frame rate: this
  is what made the loading screen look slow. Move fast and briefly
  (`crates/aaru/src/view/motion.rs`), and use light or opacity for anything slow.
- One background and one yellow mark for all the rows of the menu, past fights, Settings and
  Help included, and the same for the list of the settings (`motion::Marks`). A row gives its
  place, not its position on the screen, so that they follow the wheel and the window's size.
  GPUI rounds every height to whole pixels before stacking the rows: 30 at 125% is 37 pixels,
  not 37.5. Whatever counts rows by itself goes through `menu::laid_out`, or it drifts.
- Ask for a frame only while something moves (`Stats::animate`): the game is
  running at the same time.
- GPUI limits a window without the focus to 30 frames per second, so the overlay
  always was, and the window while the game loads. `inactive_frame_interval` is
  now `overlay::SHORTEST_FRAME`, 12 ms. The action to play is never faded or moved
  sideways. Under Xvfb no window has the focus: measures made there show this limit.
- `.hover()` only works at once on an element with an `.id()`: without one, GPUI
  does not draw again when the mouse comes in or leaves.
- A change of hover draws the whole page again: whatever goes through a long list
  has to be kept between frames (`Stats::wish_page`).
- A page that scrolls lays out everything it holds, out of sight too, for each frame. The
  200 hits of a fight took 80% of that time, so `Stats::hit_lines` only builds those in
  sight. Do the same for any other long list inside a page; alone, it is a `uniform_list`.
- To measure on a real screen, start the application with `AARU_FRAMES=<file>`:
  each animation of the window adds a line with the time between its frames.
- An image that is not ready when its place is drawn fades in, over a grey shape that
  breathes (`crates/aaru/src/arrival.rs`). `picture` does all of it. The shape waits 0.15 s, so that
  images read from the disk do not make it flash, and is only drawn for an image on its way:
  not without a network, nor with downloads turned off. It is drawn 30 times per second at
  most, and only in sight. Without animations, it is still and nothing fades. The overlay and
  the elements of the loading screen have no shape (`without_shape`). The Map page draws its
  own images, without any of this.
- While the wishes or the history are read, a light goes along the bottom of the page's header
  (`crates/aaru/src/view/sweep.rs`), 30 times per second at most, and not at all without animations.
- The Map page moves with `crates/aaru/src/view/map/moves.rs`. The points of a kind come together,
  from the middle of the window to its edges: only the kind has a clock (`Wave`), and the
  size of a point follows from its place on the map. So thousands of them cost nothing more, and
  a zoom or a drag never starts them again. They grow instead of fading, as GPUI has no
  opacity for a single painted image. `MapView::marks` only builds what is in sight.
- `MapView::go` moves the camera, and `Moves::aim` tells where to: only the images of the
  place where it arrives are asked for. Further than a window and a half, it is there at once.
  A touchpad's small zooms are not animated: they already follow the fingers.
- Measured on 2026-12-29 in the cloud, with 14,000 points turned on (time of the processor for
  a frame, median): 9.3 ms before, 7.8 after, 7.5 while points come. From afar, 6 ms in all cases.
- The menu has one background (`Motion::background`), not one per row: rows only
  tell which one is under the mouse. It goes back to the page on display when the
  mouse leaves the whole menu, and the mark on the left never leaves that page. A row
  whose context menu is open keeps the background until it closes (`Marks::held`).
- The rows of the menu come from `Page::MENU`, by group. The first group stays in sight, the
  others scroll with the past fights in one `uniform_list`: every row has the same height
  (`MENU_PITCH`). In a low window, the namecard shrinks to leave room for them.
- `Model::linked` tells whether the game is connected, or a recording is played. Without it,
  what only the game can fill is hidden: the pages of `Page::needs_game` (they come last in
  `Page::MENU`, so that no other row moves), the location on the overview, and on the map the
  radar's switch, a route's and the empty list of chests. Do the same for anything new of that kind. When
  the game closes, `Stats::follow_link` turns the current fight on display into a past one.
- `Settings::animations` turns all of them off, the ready-made components' too
  (`follow_animations`). The welcome screen is then skipped. The system's own choice
  counts too, "Animation effects" on Windows: in the code, test `Stats::animated`, not
  the setting.
- At every launch, the logo of the welcome turns into its outline and goes to its
  place in the overview (`Stats::flight`). It is drawn behind the application, and
  has to be faint before the first blocks arrive: never over them. It ends
  exactly where the overview draws its own (`overview::LOGO_SIZE` and `LOGO_OUT`).
- What grows is drawn as shapes (`crates/aaru/src/view/logo.rs`): an image goes from pixel
  to pixel, and a line would get thicker.

## First launch

An entrance and the questions (Discord, one for each scene of the overlay, the other tools,
opening with the computer) come before the waiting screen (`crates/aaru/src/view/onboarding.rs`), only when nothing was
ever saved: neither `settings.toml` nor an account (`accounts::first_launch`).

After an update, only the questions that it brought are asked, once, without the entrance:

- `Settings::asked` holds what was already offered (`Step::offers`). Without it in the file, it
  is what 0.1.3 offered. A new name there is all it takes: its question comes back by itself after
  the update, with what the player already decided as they left it. Refusing changes none of it.
  Keep them few, for what is off by default and that most players would want.
- What the player already chose in the settings is not offered. What this system cannot do yet
  stays to be asked: opening with the computer comes once Aaru is installed.
- They come when the window first opens, never by themselves for an Aaru in the notification
  area. Everything else goes on behind, Discord and the overlay included.
- The news of the update (`whats_new.rs`) wait for the end of the questions.
- Exploration shows the radar and the circle, the fight the last actions, the DPS and the buffs,
  the wishes the pity and Radiance, drawn for real (`Preview`): each can be ticked, one at least.
- Each picture plays a short story, over and over: an area then a character for Discord, a walk to
  two chests, the first rotation of a real fight (`assets/onboarding/fight.json`), a few wishes until a 5-star, and a computer that starts. Like the
  tools', they are functions of the time alone (`overlay/preview/playing.rs`, and `examples.rs`
  for those without the overlay). Without animations, each stays on one readable moment.
- The tools are on by default: their question tells that they exist, and "Not now" turns them off.
  `Tools::by_default` is true until the player chooses, there or in the settings. Its picture
  (`onboarding/tools.rs`) is a story of 9 seconds that starts again: every part is a function of
  the time, without a state of its own, and without animations it stays on the moment when both
  codes show.

In both cases:

- Nothing is saved before the last answer, and on a real first launch, Discord shows nothing
  either. Left before the end, the questions come back at the next launch.
- A button in the Help settings plays it again, with `--replay` too. Accounts
  stay, and the answers replace the settings. The system keeps the one about the computer.
- To see it as a new player does, start Aaru with `APPDATA` and `LOCALAPPDATA` set to empty
  folders. Outside Windows, set `HOME` to an empty folder, with `APPDATA`, `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME` unset. It does not come by itself with
  `--replay`.
- **Set or unset all of these variables, never only some**: an ordinary launch moves the data of
  older versions, and deletes the originals. Before deleting the folder of a check, look for
  `accounts` in its data folder: it can be the only copy of the real accounts. Aaru closed, repair:
  - The new folders were temporary, not the old one (`XDG_DATA_HOME` alone, or `LOCALAPPDATA`
    without `APPDATA`): the real accounts are in the temporary folder. Move back what is there, each
    to its real place: `accounts`, `stages.json` and `*.secret`, then `unknown.log` and
    `not-installed.txt` from the state folder, and the settings if `XDG_CONFIG_HOME` was set. Never
    over one that is there: put aside first an `accounts` that a launch created since.
  - The old folder was temporary, not the new ones (`APPDATA` alone, or `HOME` with a real
    `XDG_DATA_HOME`): the real data folder got an `accounts` that hides what was not moved yet. Only
    if it lacks the accounts expected, and the old folder has them: move that `accounts` out, start
    Aaru as usual, and it moves the old data. Keep what was moved out until everything was seen in
    Aaru. A key entered meanwhile has to be entered again, and `stages.json` may be replaced.
- What the questions show is made up. The overlay is the real one's drawing (`Preview`): a fight
  over a drawn screen, the pity over a character's wish art, downloaded like the other images, larger than it is in the game to be readable, the chests over a
  screenshot of the game by the maintainer (`crates/aaru/assets/onboarding/game.webp`), cut to what they show,
  without any identifier. A line under each says that they are an example. The radar's map is
  the real one of that place, downloaded like any other: HoYoverse's map never goes in the
  repository.

## Settings

One section for each subject (`Tab::MENU` in `crates/aaru/src/view/settings.rs`), asked by the maintainer on
2026-12-29 so that General does not collect everything. A new setting goes with its subject:

- General: the application itself (language, animations, background, installation).
- Accounts: those Aaru has data for, and deleting one.
- World: what is recorded and counted about the world. What the Map page shows is chosen there.
- Play sessions: when the game was played. Not in the menu on the left, already long.
- Third-party services: every switch for what Aaru asks to websites by itself.
- Teyvat.me: sending the account there. A section of its own, chosen by the maintainer on a mockup
  (2026-12-30): it sends data, when the third-party services are only asked for some. Reading the points of its map again by
  itself is there too, under the import.
- Release notes: what each version of Aaru changed, the latest one open. A click on the version
  at the bottom left opens it too, unless an update waits there. GitHub is asked when the
  section opens, once for as long as Aaru runs, and again when a newer version is out. With
  "Look for updates" off, only a click on the button asks.
- Help: reporting a problem, the Discord server, diagnostic information, the introduction.
  Installed versions keep the server's invite (`COMMUNITY`): never revoke it.
- The license and the rights are in Acknowledgements.
- The buoy beside Settings, at the bottom of the menu, opens Help. Settings opens the other
  section last shown, never Help.

What only matters once a switch is on goes under it, along a line on the left:
`with_choices`. The choices of the DPS are under it, or on their own when only OBS has the DPS, so
that they are never under a switch that is off.

Overlay and streaming starts with OBS, whose address stays in sight, then sorts the elements by
scene: `layout::Scene`, for exploration, fights and wishes. A scene
is only a way to sort the settings and the preview, as the maintainer insisted: no switch for a scene, no
priority, one address for OBS. Its preview and its rows have the same width, 800 px at most. In the
preview (`crates/aaru/src/view/placement.rs`), an element is dragged into place, or clicked to go to its
switch, which lights up. One that is off is a dotted outline with its name. The shape of the screen
is chosen above it, by default that of the game when the overlay was last over it
(`Settings::game_size`): the maintainer has an ultra-wide screen. It only changes the preview, since a place
is counted from the edges. Enlarge gives it the whole window.

A setting that is on or off is a `Toggle` (`crates/aaru/src/view/toggle.rs`), and `Toggle::row` puts it at
the end of its words: the whole row acts on a click and lights up under the mouse. Rows are never
wider than `CONTENT_WIDTH`, even in a page that is, or the eye no longer finds which switch goes
with which words. `Toggle::alone` is for the few places without a row, and for the switch of the
danger zone, which must not be turned on by a click beside it.

"Report a problem" only opens GitHub's forms in the browser: nothing is sent.

## Without its window

Three settings, off by default: closing the window leaves Aaru in the notification area, Aaru
opens there with the computer, and it notifies before a loss.

- Hidden, the window does not exist: Wayland cannot hide one. `Stats` outlives it, with the
  page on display, the overlay and Discord. What needs a window goes in
  `Stats::enter_window`, called each time it opens, and not in `Stats::new`.
- Aaru never stays without any way back: with no notification area, closing the window quits.
  If the area goes away, or is still not there 20 s after a hidden start, the window opens.
  It also opens when the capture fails.
- The icon (`crates/aaru/src/tray.rs`) comes from the `tray-icon` crate, which speaks D-Bus by itself
  on Linux. `home::watch` looks at it every 100 ms, always between two updates: Windows
  answers with messages to our windows.
- Its crystal turns red during a fight, and so does the icon of the taskbar on Windows, with
  `aaru-fight.ico`, resource 2 of `aaru.rc`. On Linux, the desktop takes the taskbar's icon
  from the menu entry, so it stays blue. `aaru-fight.ico` and the `tray*.png` are made from
  the `.svg`, framed as in `aaru.ico` (`viewBox="4 -3 248 248"`).
- A notification tells what is about to be lost (`crates/aaru/src/alerts.rs`), three
  days before: the lines of the overview say the same, sooner (`view/reminders.rs`). Once for
  each deadline, noted in the account's `alerts.json`; for the fights, once for each length
  chosen, since some go every day. Only while Aaru waits for the game, and not when its window
  has the focus. A click opens the overview. It stays among the notifications of the desktop
  until a click, the game opening, Aaru's window having the focus, or Aaru closing. Noted once
  the desktop has kept it for a minute, once dismissed or clicked; otherwise tried again an
  hour later.
  - Windows: by WinRT. The icon of the notification area can notify too, but Windows erases
    those after 6.5 s, icon or not, and never lists them (seen on 2026-12-30). The name and the
    picture come from `HKCU\Software\Classes\AppUserModelId\JiveOff.Aaru`, written before each
    one, and removed when the setting is turned off or Aaru uninstalled.
  - Linux: by D-Bus, `org.freedesktop.Notifications`.
- One Aaru at a time (`crates/aaru/src/instance.rs`): opened again, it calls the first one, which shows
  its window. There is one per settings folder on Windows, which names the event, and one per data
  folder on Linux. There, a lock (`flock`) on the data folder tells who is the first, and a socket
  only carries the calls: two that look for the socket in different folders still cannot share the
  data. The second one then closes without showing the first, and says so in the terminal. On a
  disk that refuses locks, the socket decides alone, and two opened at the same instant could both
  stay. An older Aaru has no lock: its `aaru.sock`, in the old folder, is looked for too. Never with
  `--replay`. It is given up first when quitting, or the Aaru started by an update would call the
  one that leaves.
- With the computer (`crates/aaru/src/startup.rs`): `--hidden`, from a file in
  `~/.config/autostart` on Linux, or a task of Windows' scheduler, since the registry and the
  Startup folder do not open a program that asks for administrator rights. The system is asked
  each time, nothing is kept in our settings. If Aaru's folder moved, opening Aaru corrects
  it. On Windows, `startup::available()` wants an Aaru installed in `Program Files` (see
  [releases.md](../releases.md#installer)): otherwise, neither the setting nor the question
  shows. The start at login itself was never tried there.
- Tried on 2026-12-29 in Plasma 6 on Wayland, restarting the session too. Not on
  Windows yet.

## Overlay

A second, transparent window placed over the game's: DPS, damage and team, by default at
the bottom left, last actions played, by default at the top under a boss's life and
timer, and next action of the rotation during a training, by default under the character. Off by default. It has its own section in the settings, and the
Training page has the same switch.

What is over the game has six switches, which ignore each other (asked by the maintainer on
2026-12-29): `Settings::overlay` for the DPS and all that goes with it, up to the rotation,
`overlay_actions` for the last actions (never used, it follows the DPS: `shows_actions`),
`overlay_buffs` for the active buffs (never used, it follows the DPS: `shows_buffs`),
`overlay_pity` for the pity over the wish screen (it follows the DPS too: `shows_pity`),
`overlay_radiance` for the count of Capturing Radiance there (it follows the pity:
`shows_radiance`), and
`overlay_chests.on` for the nearby chests and the guide of a farming route ("Show in game" on the
Map page). Off, the guide is hidden and its switch is disabled, but the route goes on: it comes back
as it was. While a route is followed, the lists of the Map page have a line to stop it. The window is there for any switch (`Stats::wants_overlay`).
OBS always has the DPS, and the others with their switch.
The chests kept during fights (`Chests::in_fights`) are an element of the fight scene, with their own
place there: `Layout::fight_radar`, the same as elsewhere until it is moved. They slide from one to
the other (`Crossing`), in OBS too, and are there at once without animations.

- Nothing is injected. `Follower` finds the game's window (Unity's window class,
  owned by the process seen in the system's list), reads its position, and covers
  its inside. It hides when the game is not in front. Exclusive full screen, if
  the game ever used it, would hide the overlay.
- Never call `Follower::follow` inside an update: moving a window sends messages
  that update the application again.
- The window lets clicks through thanks to `WS_EX_TRANSPARENT` with
  `WS_EX_LAYERED`, set after GPUI has created it.
- Sizes follow the window's, on the assumption that the game draws its interface
  at full size from 1920 × 1080. Seen on one 1920 × 1200 screenshot only.
- Elements are dragged into place in the settings. `Place` keeps a distance to the
  nearest edge, or to the middle, in the units of a 1920 × 1080 screen: like the
  game's interface, it holds in a window of another size or shape. The settings
  draw the overlay with the same code (`Preview`), over a rough copy of the
  game's interface measured on one screenshot. On another shape of screen, each part of that
  copy keeps to its edge: a guess, not seen in the game.
- The next steps go under the action when there is no room on its right.
- The last actions (`Log`) are the last turns of `gcsim::turns`, written as in the
  copied notation. A burst is filled, a skill outlined, with a thick line under it when
  held. They show without the DPS too, with a switch that follows it until it
  is used (`shows_actions`). Their box has a fixed size, since GPUI only knows
  the width of a text once drawn: `Played::width` estimates it to keep what fits. A burst
  pressed without energy shows for 5 s, then goes away (`failed_bursts`). Seen over the
  game on 2026-12-28, with Skirk's `hE`.
- Buffs on the character played (`overlay/buffs.rs`, asked by a tester), by default under the character, above the next action of a training. One
  tile for each talent, weapon or set (`Combat::active_buffs`), with the giver's face and a ring
  that empties, in the colour of the giver's element, or from green to red with the time left (`Ring`). Always
  red for what weakens. The ring is only
  there to be seen: a buff goes when the game takes it off. It stops while a menu or the pause is
  open (`[menu]`), as the game does, and goes on from there
  (`Combat::play_on`). With other players nothing stops: an enemy listed over 0.5 s after the
  menu opened (`[engaged]`) tells it, and the ring catches up. Not seen over the game yet. They get smaller over 6, then make rows. No text, but for
  an option, off by default: the amount that matters most to damage, live. Left out: what a character
  gives itself without a known end, as most of it never stops (Mavuika's passive too), the
  resonances, Moonsign and what a stage gives for good. What a stage gives for a while has an
  icon of ours, as the game has no image for it in our sources.
  Asked by the maintainer on 2026-12-30: they also show outside fights, until they end, with a
  switch on by default (`overlay_buffs_anytime`). There, one that has had no ring for 30 s is left
  out (`Active::is_lasting`: a passive that never stops, or a missed end), and all go away in
  menus, as the chests do.
- Pity (`overlay/pity.rs`), by default at the top right, under the
  primogems of the wish screen: one count for each banner, with Radiance beside the characters, from the wish history. Nothing
  without a history. The Chronicled Wish only shows while it is on offer: from the list that
  the game sends (`[wish] list`, `wishes::offered`), or from `banners.json` if that list is not
  understood. The code of its kind is found by its values, never seen in the game: the WebSocket
  withholds that message, which holds the history's key. The game sends `[wish] screen` when that screen opens and at
  each change of banner, always empty: which banner is on display cannot be known. It goes when
  the menu closes for 0.5 s (`World::wish_screen`), as nothing else tells the closing. Seen in the
  game on 2026-12-30, but not with a wish. The result of a
  wish comes before its animation, and the count moves at once, even for a 5-star: the maintainer does not
  want to wait (2026-12-30).
  A count that changes rolls to its new value (`Drawing::rolling`), and a mark of Radiance lights up slowly.
  For one wish in twenty (the maintainer chose it), drawn from its time and never from its result, the emote GAMBA of 7TV
  pops up over the count of the wish's banner and pulls its lever for 1.8 s, with coins (`Drawing::gamba`, easter egg). Its 30 frames are one image, `crates/aaru/assets/emotes/gamba.webp`, in the program:
  the maintainer wants no request to 7TV. It is not under Aaru's license (`NOTICE.md`). Not without animations.
- Nearby chests (`overlay/nearby.rs`), off by default: a radar
  with the north at the top, by default in the middle of the left edge, or marks in a circle
  around the center of the screen. The settings and the Map page have the same switch.
  Within 150 m by default: a range of 100 left out a chest at 108 m. It shows what the game has announced and that is not taken, with the
  Map page's filters for chests, oculi and challenges. Not the other points of the official map:
  this close, a chest that the game does not announce is most likely opened already.
- The official map is behind the radar and the guide of a farming route (`overlay/land.rs`), with
  a switch of its own. Over the game, nine images make one that slides under the disc: GPUI
  cannot cut several of them in a circle. The guide takes the place of the radar. The
  circle around the character, when it is on, shows the stops of the step instead of the chests:
  the next one stands out, even when another is closer.
- No packet known gives the camera's direction. The top of the circle is where the character
  faces: right while walking, wrong while looking around. The radar does not depend on it.
- The position comes about twice a second (`glide.rs` fills the gaps: a steady pace from one
  place to the next, a spring for the direction, since the character turns at once). The radar is
  drawn 30 times a second at most while the player walks, not at all when they stand still. With
  the circle, every frame while they turn.
- GPUI rounds each part of a drawing to the screen's pixels on its own: what moves is put on a
  whole pixel (`Ui::whole`), or a picture shakes in its frame.
- A finished fight stays 6 s after its last hit, its last actions 2 s (the maintainer, 2026-12-29: 15 s
  was too long). The marks of the circle fade out where another element is.
  Those in nearly the same direction move apart, their tips still show the way.
  They get smaller and fainter with the distance, counted from the nearest one.
- The radar zooms by itself on the nearest target, from 40 m to 10 m away (asked by the maintainer on
  2026-12-29): down to 18 m from the middle to the edge. The span only depends on the distance,
  so it cannot go back and forth, and it takes half a second when another target becomes the
  nearest. What is further stays at the edge, dimmed. The ring keeps a round number of metres.
- The whole overlay, over the game and for OBS, hides while the player only watches (asked by
  the maintainer on 2026-12-29), see `World::watching`:
  - In scenes: the game tells the position about twice a second even when the player stands
    still, and stops while a scene plays. Two scenes recorded live: 31.6 s and 65.7 s without any.
    It also stops 10 to 66 times an hour in ordinary play, nearly always after motion state 37,
    for a reason not known: the player stands still, and comes back at the same place. These do
    not count. It goes on in menus and in the
    pause. In 46 fights, 1.42 s at most, but for one attack that stopped it for 6.8 s: attacking
    counts as playing.
  - In the dialogues that hold the player, where the position goes on: `[talk]` in
    `config/protocol.toml`. Twelve starts seen, each with its end 5 to 115 s later, a choice of
    answers included. Two are known to hold the player. Some dialogues that hold them
    too have no start, and look like standing still (one of 3 minutes): the overlay stays there.
  - In loading screens, teleports included, from `[loading]`: one start and one end each, in 65
    of 65. The end comes before the game's picture, so the overlay waits 1.5 s more: tuned by eye,
    as no message tells when the picture is back. In 13 of the 65, the player stayed at the same
    place, for a reason not known: it hides then too, for a few seconds.
  - Not in a video: in the only one recorded live, the position went on and no message was its
    own. The game told a menu was open (`[menu]`) all along, so the nearby chests hide.
- The nearby chests hide in menus and in the pause (`[menu]`), and as soon as Windows shows the
  mouse's pointer over the game for 0.7 s: it does in every dialogue and menu, not while
  exploring, unless Alt is held. This covers the dialogues
  without a start. It only counts once it was seen hidden, and most likely says nothing with a
  controller. On Linux, the X server gives the pointer's image, which Wine empties to hide it: tried
  with a small program in Wine 9 on X11, not with the game nor Xwayland. The figures of a
  fight stay there: it is when they are read. The chests also hide during fights, in domains and in someone else's world. Seen over the game by the maintainer on
  2026-12-29 (the radar).
- Keys are the game's default ones, named after the player's keyboard layout (`A`
  for the burst on AZERTY). Keys changed in the game are not known.
- The countdown starts from the last step as it was played, not from the start of
  the rotation. "Late" uses the same threshold as the review.
- To look at it on Linux without the game: `--replay` with a capture whose times are close
  to now, and any X11 program that passes for the game, in front:
  `(exec -a GenshinImpact.exe python3 some_window.py)`. Without a graphics card, KWin needs
  `KWIN_COMPOSE=Q` and Sway `WLR_RENDERER=pixman`.

## Memory

Measured on 2026-12-29 in Xvfb, with a made-up account of 45 characters and without a
graphics card. Private memory without the files read from disk nor the graphics card's:

| | Before | After |
|---|---|---|
| Overview | 85 MB | 61 MB |
| Every character opened, then the other pages | 259 MB | 96 MB |
| The same tour once more | not measured | 98 MB |

- An artwork is 1400 × 700, so 4 MB once decoded, and GPUI's own cache never forgets one.
  `crates/aaru/src/pictures.rs` keeps 32 MB of images, plus those of the page on display.
- glibc kept what was freed: `give_memory_back`, in `main.rs`.
- At launch, before any account is opened, Aaru's own data takes about 5 MB. The rest is the
  graphics driver, and the program itself (about 35 MB read from the file, which the system
  can take back).
- Not measured: Windows, a real graphics card, and a long session with the game.

### For OBS

The same overlay as a web page (`Settings::streaming`, off by default, port 22781), for
streams that capture only the game. Each of the two has its switch in the same section
of the settings, and everything else there is for both: what is shown, its places and
animations.

- It is drawn once: `Drawing` makes `Node`s (`crates/aaru/src/overlay/node.rs`) with GPUI's
  own style methods. A `Node` becomes a GPUI `Div`, or HTML for the page. A style that
  is not written in HTML fails the test `the_whole_drawing_exists_in_html`: add it to
  `Css::style`.
- GPUI can run in a browser (`gpui_platform_web`, WebAssembly). Not chosen: the
  drawing would need a crate and a build of its own, its fonts would have to be
  added to its build, and it needs WebGPU or WebGL, which OBS may have turned off.
- `crates/aaru/src/overlay/web.rs` draws while a page is open, at the size of each one, and
  `crates/aaru-core/src/local/page.rs` sends the result. The page only changes what differs. Movements come from
  Aaru, frame by frame.
- It does not hide when the game is not in front, since OBS still shows the game.
- The address has no key: it would show in OBS. The page asks for its images and its
  drawings by the name `127.0.0.1` or `localhost`, and from itself: anything else is refused.
- OBS does not try again when a page cannot be opened, so Aaru has to be there first. Once
  open, the page finds Aaru again by itself.
- The browser draws the letters, with the same Inter, sent by `crates/aaru-core/src/local/page.rs`. Compared with GPUI
  on Linux on 2026-12-29, the same font gives the same layout within a few pixels. Never seen
  in OBS, nor on Windows.
