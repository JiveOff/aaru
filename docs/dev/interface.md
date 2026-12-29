# Window and overlay

Animations, first launch and overlay.

## Animations

- GPUI already draws with the graphics card, but places everything on whole
  pixels. A slow movement therefore goes in visible steps, at any frame rate: this
  is what made the loading screen look slow. Move fast and briefly
  (`app/src/view/motion.rs`), and use light or opacity for anything slow.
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
- The menu has one background (`Motion::background`), not one per row: rows only
  tell which one is under the mouse. It goes back to the page on display when the
  mouse leaves the whole menu, and the mark on the left never leaves that page.
- The rows of the menu come from `Page::MENU`, by group. The first group stays in sight, the
  others scroll with the past fights in one `uniform_list`: every row has the same height
  (`MENU_PITCH`). In a low window, the namecard shrinks to leave room for them.
- `Settings::animations` turns all of them off, the ready-made components' too
  (`set_reduce_motion`). The welcome screen is then skipped.
- At every launch, the logo of the welcome turns into its outline and goes to its
  place in the overview (`Stats::flight`). It is drawn behind the application, and
  has to be faint before the first blocks arrive: never over them. It ends
  exactly where the overview draws its own (`overview::LOGO_SIZE` and `LOGO_OUT`).
- What grows is drawn as shapes (`app/src/view/logo.rs`): an image goes from pixel
  to pixel, and a line would get thicker.

## First launch

An entrance and two questions (Discord, overlay) come before the waiting screen
(`app/src/view/onboarding.rs`), only when nothing was ever saved: neither
`settings.toml` nor an account (`accounts::first_launch`).

- Nothing is saved, and Discord shows nothing, before the last answer. Left before
  the end, the questions come back at the next launch.
- A button in the general settings plays it again, with `--replay` too. Accounts
  stay, and the answers replace the two settings.
- To see it as a new player does, start Aaru with `APPDATA` (`HOME`
  outside Windows) set to an empty folder. It does not come by itself with `--replay`.
- What the questions show is made up. The overlay is the real one's drawing
  (`Preview::fighting`), larger than it is in the game to be readable.

## Overlay

A second, transparent window placed over the game's: DPS, damage and team, by default at
the bottom left, last actions played, by default at the top under a boss's life and
timer, and next action of the rotation during a training, by default under the character. Off by default. It has its own section in the settings, and the
Training page has the same switch.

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
  game's interface measured on one screenshot.
- The next steps go under the action when there is no room on its right.
- The last actions (`Log`) are the last turns of `gcsim::turns`, written as in the
  copied notation. A burst is filled, a skill outlined, with a thick line under it when
  held. They come and go with the DPS. Their box has a fixed size, since GPUI only knows
  the width of a text once drawn: `Played::width` estimates it to keep what fits. A burst
  pressed without energy shows for 5 s, then goes away (`failed_bursts`). Seen over the
  game on 2026-12-28, with Skirk's `hE`.
- Keys are the game's default ones, named after the player's keyboard layout (`A`
  for the burst on AZERTY). Keys changed in the game are not known.
- The countdown starts from the last step as it was played, not from the start of
  the rotation. "Late" uses the same threshold as the review.
- To look at it on Linux without the game: `--replay` with a capture whose times are close
  to now, and any X11 program that passes for the game, in front:
  `(exec -a GenshinImpact.exe python3 some_window.py)`. Without a graphics card, KWin needs
  `KWIN_COMPOSE=Q` and Sway `WLR_RENDERER=pixman`.

### For OBS

The same overlay as a web page (`Settings::streaming`, off by default, port 22781), for
streams that capture only the game. Each of the two has its switch in the same section
of the settings, and everything else there is for both: what is shown, its places and
animations.

- It is drawn once: `Drawing` makes `Node`s (`app/src/overlay/node.rs`) with GPUI's
  own style methods. A `Node` becomes a GPUI `Div`, or HTML for the page. A style that
  is not written in HTML fails the test `the_whole_drawing_exists_in_html`: add it to
  `Css::style`.
- GPUI can run in a browser (`gpui_platform_web`, WebAssembly). Not chosen: the
  drawing would need a crate and a build of its own, its fonts would have to be
  shipped, and it needs WebGPU or WebGL, which OBS may have turned off.
- `app/src/overlay/web.rs` draws while a page is open, at the size of each one, and
  `src/page.rs` sends the result. The page only changes what differs. Movements come from
  Aaru, frame by frame.
- It does not hide when the game is not in front, since OBS still shows the game.
- The address has no key: it would show in OBS. The page asks for its images and its
  drawings by the name `127.0.0.1` or `localhost`, and from itself: anything else is refused.
- OBS does not try again when a page cannot be opened, so Aaru has to be there first. Once
  open, the page finds Aaru again by itself.
- The letters come from the browser: compared with GPUI on Linux on 2026-12-29, the same
  font gives the same layout within a few pixels. Never seen in OBS, nor on Windows.
