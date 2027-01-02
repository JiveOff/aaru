//! Listening to the game: its frames, and what is read of them.

pub mod client;
pub mod decoder;
pub mod follow;
#[cfg(any(windows, target_os = "linux"))]
pub mod game;
pub mod health;
#[cfg(any(windows, target_os = "linux"))]
pub mod live;
pub mod recorder;
pub mod replay;
pub mod report;
pub mod session;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;
