//! Inter, the letters of the window, of the overlay and of its web page: the same everywhere.
//! Made by `crates/aaru-core/src/fonts/make.py`, which says what is left out.

pub const FAMILY: &str = "Inter";

/// File, weight and content.
pub const FILES: [(&str, u16, &[u8]); 4] = [
    (
        "Inter-Regular.ttf",
        400,
        include_bytes!("fonts/Inter-Regular.ttf"),
    ),
    (
        "Inter-Medium.ttf",
        500,
        include_bytes!("fonts/Inter-Medium.ttf"),
    ),
    (
        "Inter-SemiBold.ttf",
        600,
        include_bytes!("fonts/Inter-SemiBold.ttf"),
    ),
    (
        "Inter-Bold.ttf",
        700,
        include_bytes!("fonts/Inter-Bold.ttf"),
    ),
];

pub fn file(name: &str) -> Option<&'static [u8]> {
    let known = FILES.iter().find(|(file, ..)| *file == name);
    known.map(|(_, _, content)| *content)
}
