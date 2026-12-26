//! Shared layout of the optional LPDB 12 replacement and its on-screen labels.
pub const FACE: &[u8] = include_bytes!("../assets/NotoSans-SemiBold.ttf");
pub const SHEET: &str = "Fonts/Demonica-Noto-v1.png";
pub const CAP: f32 = 8.4;
pub const MARGIN: f32 = 0.1;
pub const LETTERS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
pub const FIRST: usize = 305;
pub const PERIOD: usize = 162;

#[path = "hd_font/pack.rs"]
mod pack;
pub use pack::write;
