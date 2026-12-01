// the app's colours and measurements in one place, so every screen uses the same numbers

// the whole palette is here even where nothing native uses a colour yet
#![allow(dead_code)]

use crate::gfx::{Color, TextStyle, Weight};

pub const BG: Color = Color::BLACK;
pub const PANEL: Color = Color::hex(0x111113);
pub const SURFACE: Color = Color::hex(0x1d1d20);
pub const SWITCH_ON: Color = Color::hex(0x2c2c2c);
pub const TEXT: Color = Color::WHITE;
pub const TEXT_SECONDARY: Color = Color::WHITE.with_alpha(0.64);
pub const TEXT_TERTIARY: Color = Color::WHITE.with_alpha(0.38);
pub const ACCENT: Color = Color::hex(0xff5c8a);

// css blur(28px) saturate(180%), and 48 is that same blur in android's radius units
pub const GLASS_BLUR: f32 = 48.0;
pub const GLASS_SATURATION: f32 = 1.8;
pub const GLASS_TINT: Color = Color::rgba(20.0 / 255.0, 20.0 / 255.0, 22.0 / 255.0, 0.72);

pub const RAIL_X: f32 = 10.0;
pub const RAIL_W: f32 = 52.0;
pub const CONTENT_X: f32 = 88.0;
pub const CONTENT_X_RAIL_HIDDEN: f32 = 52.0;
pub const RIGHT_PANE_W: f32 = 340.0;
pub const GUTTER: f32 = 32.0;

// the quick hover and colour fades
pub const HOVER: f32 = 0.16;

// body text is inter semibold at 13px, and every other size scales from it
pub fn font(size: f32, color: Color) -> TextStyle {
    TextStyle::new(size, Weight::SemiBold, color)
}

pub fn bold(size: f32, color: Color) -> TextStyle {
    TextStyle::new(size, Weight::Bold, color)
}
