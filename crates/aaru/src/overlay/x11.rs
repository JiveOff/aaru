//! Where the game's window is, asked to the X server. Wine's windows are X11 ones, on
//! Wayland too, through Xwayland. The game itself is not touched: only the position of its
//! window is read, and whether the mouse's pointer shows.

use std::env;
use std::time::{Duration, Instant};

use aaru_core::capture::{game, report};
use anyhow::{Context, Result};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, Rectangle, StackMode, Window,
};
use x11rb::rust_connection::RustConnection;
use xkeysym::Keysym;

use super::Keys;
use super::cut::Strip;

/// Looking for the game, for the screens and for the keyboard is not free.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Where the keys are on the keyboard, whatever is printed on them.
const SKILL: u8 = 26;
const BURST: u8 = 24;
const SLOTS: u8 = 10;

/// In a corner of the game.
const PIXEL: Strip = [0, 0, 1, 1];

/// Left, top, width and height.
type Area = [i32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Such as "DP-1", as on Wayland.
    pub name: Option<String>,
    area: Area,
}

/// Of the game's window, without its frame, when it is in front.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub window: Area,
    /// The one with most of the game.
    pub screen: Screen,
}

impl Place {
    /// In shares of the screen: Xwayland does not always count in the desktop's pixels.
    pub fn on_screen(&self) -> [f32; 4] {
        let [left, top, width, height] = self.window.map(|l| l as f32);
        let [x, y, w, h] = self.screen.area.map(|l| l as f32);
        [(left - x) / w, (top - y) / h, width / w, height / h]
    }
}

#[derive(Default)]
pub struct Follower {
    server: Option<Server>,
    looked: Option<Instant>,
}

impl Follower {
    pub fn place(&mut self) -> Option<Place> {
        let look = self.looked.is_none_or(|at| at.elapsed() >= LOOK_EVERY);
        if look {
            self.looked = Some(Instant::now());
            if game::is_open() != Some(true) {
                self.server = None;
            } else if self.server.is_none() {
                let server = Server::connect();
                self.server = server.inspect_err(|e| eprintln!("overlay: {e:#}")).ok();
            }
        }
        let server = self.server.as_mut()?;
        let place = server.look(look).and_then(|()| server.place());
        // The server may be gone. If not, a new connection does no harm.
        place.unwrap_or_else(|_| {
            self.server = None;
            None
        })
    }

    /// What is printed on the game's default keys, with the player's keyboard.
    pub fn keys(&self) -> Keys {
        self.server.as_ref().map(|s| s.keys).unwrap_or_default()
    }

    /// Whether the mouse's pointer shows, as of the last [`Self::place`]. The game hides it
    /// while the player explores or fights, and shows it in dialogues and menus.
    pub fn pointer(&self) -> Option<bool> {
        let server = self.server.as_ref().filter(|server| server.pointers)?;
        let image = server.connection.xfixes_get_cursor_image().ok()?;
        // To hide it, Wine gives it an image with nothing on it.
        let image = image.reply().ok()?.cursor_image;
        Some(image.iter().any(|pixel| pixel >> 24 != 0))
    }

    /// Whether the desktop shows the game through the overlay's window.
    pub fn composited(&self) -> bool {
        self.server.as_ref().is_none_or(|server| server.composited)
    }

    /// Puts our own window over the game, and lets every click through it. `strips`: all that
    /// is left of it, or `None` for the whole window.
    pub fn cover(&mut self, own: u32, place: &Place, strips: Option<Vec<Strip>>) {
        if let Some(server) = &mut self.server {
            // It fails if a window has just closed: the next turn sees it.
            let _ = server.cut(own, strips);
            let _ = server.cover(own, place.window);
        }
    }
}

struct Server {
    connection: RustConnection,
    root: Window,
    active: u32,
    /// The X server's name for whoever composites the windows.
    compositor: u32,
    composited: bool,
    /// It can tell the image of the mouse's pointer.
    pointers: bool,
    screens: Vec<Screen>,
    keys: Keys,
    front: Option<(Window, bool)>,
    /// Our own window and its place. `None`: to put above the others again.
    covered: Option<(u32, Area)>,
    /// Our own window and what is left of it.
    cut: Option<(u32, Vec<Strip>)>,
}

impl Server {
    fn connect() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots.get(screen).context("no screen")?;
        let root = root.root;
        let atom = |name: String| -> Result<u32> {
            Ok(connection
                .intern_atom(false, name.as_bytes())?
                .reply()?
                .atom)
        };
        let active = atom("_NET_ACTIVE_WINDOW".into())?;
        let compositor = atom(format!("_NET_WM_CM_S{screen}"))?;
        connection.randr_query_version(1, 5)?.reply()?;
        connection.res_query_version(1, 2)?.reply()?;
        connection.shape_query_version()?.reply()?;
        let version = connection.xfixes_query_version(4, 0);
        let pointers = version.is_ok_and(|version| version.reply().is_ok());
        Ok(Self {
            connection,
            root,
            active,
            compositor,
            composited: true,
            pointers,
            screens: Vec::new(),
            keys: Keys::default(),
            front: None,
            covered: None,
            cut: None,
        })
    }

    fn look(&mut self, now: bool) -> Result<()> {
        if !now {
            return Ok(());
        }
        let monitors = self.connection.randr_get_monitors(self.root, true)?;
        let monitors = monitors.reply()?.monitors;
        let screens = monitors.into_iter().map(|monitor| {
            let name = self.connection.get_atom_name(monitor.name)?.reply()?.name;
            let area = [
                monitor.x.into(),
                monitor.y.into(),
                monitor.width.into(),
                monitor.height.into(),
            ];
            Ok(Screen {
                name: String::from_utf8(name).ok(),
                area,
            })
        });
        self.screens = screens.collect::<Result<_>>()?;
        self.keys = self.read_keys()?;
        self.covered = None;
        self.composited = self.is_composited()?;
        let compositor = if self.composited { "yes" } else { "no" };
        report::note("Compositor", compositor);
        Ok(())
    }

    /// Without a compositor, a transparent window is a black one. It may start or stop at any
    /// time. Wayland always has one.
    fn is_composited(&self) -> Result<bool> {
        if env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
            return Ok(true);
        }
        let owner = self.connection.get_selection_owner(self.compositor)?;
        Ok(owner.reply()?.owner != x11rb::NONE)
    }

    fn read_keys(&self) -> Result<Keys> {
        let pointer = self.connection.query_pointer(self.root)?.reply()?;
        // The layout in use, for those who have several.
        let group = usize::from(u16::from(pointer.mask) >> 13 & 3);
        let count = BURST.max(SKILL) - SLOTS + 1;
        let mapping = self.connection.get_keyboard_mapping(SLOTS, count)?;
        let mapping = mapping.reply()?;
        let each = usize::from(mapping.keysyms_per_keycode);
        let printed = |code: u8| {
            let start = usize::from(code - SLOTS) * each;
            let symbols = mapping.keysyms.get(start..start + each)?;
            key(symbols, group)
        };
        let usual = Keys::default();
        let letter = |code| printed(code).and_then(|c| c.to_uppercase().next());
        let mut slots = usual.slots;
        for (slot, code) in slots.iter_mut().zip(SLOTS..) {
            *slot = printed(code).unwrap_or(*slot);
        }
        Ok(Keys {
            skill: letter(SKILL).unwrap_or(usual.skill),
            burst: letter(BURST).unwrap_or(usual.burst),
            slots,
        })
    }

    fn place(&mut self) -> Result<Option<Place>> {
        let active =
            self.connection
                .get_property(false, self.root, self.active, AtomEnum::WINDOW, 0, 1)?;
        let active = active.reply()?;
        // None when a Wayland window is in front.
        let active = active.value32().and_then(|mut windows| windows.next());
        let Some(window) = active.filter(|window| *window != x11rb::NONE) else {
            return Ok(None);
        };
        let known = self.front.filter(|(front, _)| *front == window);
        let is_game = match known {
            Some((_, is_game)) => is_game,
            None => self.is_game(window)?,
        };
        self.front = Some((window, is_game));
        if !is_game {
            return Ok(None);
        }
        let size = self.connection.get_geometry(window)?;
        let corner = self
            .connection
            .translate_coordinates(window, self.root, 0, 0)?;
        // Closed in the meantime.
        let (Ok(size), Ok(corner)) = (size.reply(), corner.reply()) else {
            self.front = None;
            return Ok(None);
        };
        let window = [
            corner.dst_x.into(),
            corner.dst_y.into(),
            size.width.into(),
            size.height.into(),
        ];
        let screen = most_covered(&self.screens, window).cloned();
        Ok(screen.map(|screen| Place { window, screen }))
    }

    /// The X server knows which process opened a window, even from a container.
    fn is_game(&self, window: Window) -> Result<bool> {
        let mask = ClientIdMask::LOCAL_CLIENT_PID;
        let client = ClientIdSpec {
            client: window,
            mask,
        };
        let answer = self.connection.res_query_client_ids(&[client])?.reply()?;
        let mut processes = answer.ids.iter().filter(|id| id.spec.mask == mask);
        let process = processes.find_map(|id| id.value.first().copied());
        Ok(process.is_some_and(game::is))
    }

    fn cut(&mut self, own: u32, strips: Option<Vec<Strip>>) -> Result<()> {
        let Some(strips) = strips else {
            if self.cut.take().is_some_and(|(cut, _)| cut == own) {
                let whole = x11rb::NONE;
                self.connection
                    .shape_mask(SO::SET, SK::BOUNDING, own, 0, 0, whole)?;
                self.connection.flush()?;
            }
            return Ok(());
        };
        if matches!(&self.cut, Some((cut, known)) if *cut == own && *known == strips) {
            return Ok(());
        }
        let rectangle = |[left, top, width, height]: &Strip| {
            Some(Rectangle {
                x: (*left).try_into().ok()?,
                y: (*top).try_into().ok()?,
                width: (*width).try_into().ok()?,
                height: (*height).try_into().ok()?,
            })
        };
        // GPUI stops drawing a window that is wholly hidden: one pixel always stays.
        let kept = [PIXEL].iter().chain(&strips);
        let rectangles: Vec<_> = kept.filter_map(rectangle).collect();
        self.connection.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            own,
            0,
            0,
            &rectangles,
        )?;
        self.connection.flush()?;
        self.cut = Some((own, strips));
        Ok(())
    }

    fn cover(&mut self, own: u32, place: Area) -> Result<()> {
        if self.covered == Some((own, place)) {
            return Ok(());
        }
        let [left, top, width, height] = place;
        // First, while it is still out of sight.
        self.connection.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            own,
            0,
            0,
            &[],
        )?;
        let place_there = ConfigureWindowAux::new()
            .x(left)
            .y(top)
            .width(width.max(1).cast_unsigned())
            .height(height.max(1).cast_unsigned())
            .stack_mode(StackMode::ABOVE);
        self.connection.configure_window(own, &place_there)?;
        self.connection.flush()?;
        self.covered = Some((own, place));
        Ok(())
    }
}

/// What a key writes on its own, among its symbols: two for each of the first layouts.
fn key(symbols: &[u32], group: usize) -> Option<char> {
    let symbol = |group: usize| symbols.get(group * 2).copied().filter(|s| *s != 0);
    let symbol = symbol(group).or_else(|| symbol(0))?;
    let printed = Keysym::new(symbol).key_char()?;
    (!printed.is_control()).then_some(printed)
}

fn most_covered(screens: &[Screen], window: Area) -> Option<&Screen> {
    let common = |start: i32, length: i32, from: i32, size: i32| {
        i64::from(((start + length).min(from + size) - start.max(from)).max(0))
    };
    let [left, top, width, height] = window;
    let covered = |screen: &&Screen| {
        let [x, y, w, h] = screen.area;
        common(left, width, x, w) * common(top, height, y, h)
    };
    let screens = screens.iter().filter(|screen| covered(screen) > 0);
    screens.max_by_key(covered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, area: Area) -> Screen {
        Screen {
            name: Some(name.into()),
            area,
        }
    }

    #[test]
    fn finds_the_screen_of_the_game() {
        let screens = [
            screen("DP-1", [0, 0, 2560, 1440]),
            screen("HDMI-A-1", [2560, 0, 1920, 1080]),
        ];
        let on = |window| most_covered(&screens, window).map(|s| s.area[0]);
        assert_eq!(on([2560, 0, 1920, 1080]), Some(2560));
        assert_eq!(on([2400, 100, 1280, 720]), Some(2560));
        assert_eq!(on([1400, 100, 1280, 720]), Some(0));
        assert_eq!(on([9000, 0, 800, 600]), None);

        let place = Place {
            window: [3040, 270, 960, 540],
            screen: screens[1].clone(),
        };
        assert_eq!(place.on_screen(), [0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn reads_what_is_printed_on_the_keys() {
        // French, then Russian.
        let key_2 = [0xe9, 0x32, 0x32, 0x22];
        assert_eq!(key(&key_2, 0), Some('é'));
        assert_eq!(key(&key_2, 1), Some('2'));
        // The last layouts are not where the first ones are.
        assert_eq!(key(&key_2, 3), Some('é'));
        assert_eq!(key(&[0x71, 0x51, 0x6ca, 0x6ea], 1), Some('й'));
        assert_eq!(key(&[0, 0], 0), None);
    }
}
