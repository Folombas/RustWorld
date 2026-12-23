//! Colour helpers: palette constants and conversions for vertex colours.

use bevy::prelude::*;

/// Build an sRGB colour from a `0xRRGGBB` literal.
pub const fn hex(v: u32) -> Color {
    Color::srgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Convert to linear RGBA components for the mesh `ATTRIBUTE_COLOR` channel.
/// Bevy multiplies vertex colours with the material base colour in linear space.
#[inline]
pub fn vertex(c: Color) -> [f32; 4] {
    let l = c.to_linear();
    [l.red, l.green, l.blue, l.alpha]
}

/// Multiply an sRGB colour by a scalar (clamped) — handy for shading variants
/// such as sun-lit vs. shadowed faces of low-poly blobs.
#[inline]
pub fn shade(c: Color, factor: f32) -> Color {
    let s = c.to_srgba();
    Color::srgb(
        (s.red * factor).clamp(0.0, 1.0),
        (s.green * factor).clamp(0.0, 1.0),
        (s.blue * factor).clamp(0.0, 1.0),
    )
}

/// Linearly blend two sRGB colours (`t` in `[0, 1]`).
#[inline]
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let a = a.to_srgba();
    let b = b.to_srgba();
    let t = t.clamp(0.0, 1.0);
    Color::srgb(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
    )
}

/// A few named colours used across the city.
#[allow(dead_code)]
pub mod palette {
    use super::hex;
    use bevy::prelude::Color;

    // Grounds & roads
    pub const ASPHALT: Color = hex(0x44474d);
    pub const ASPHALT_EDGE: Color = hex(0x3a3d42);
    pub const SIDEWALK: Color = hex(0xb9b3a6);
    pub const CURB: Color = hex(0x9a958b);
    pub const COBBLE: Color = hex(0x8f8477);
    pub const COBBLE_DARK: Color = hex(0x7c7267);
    pub const DIRT: Color = hex(0xa48a63);
    pub const DIRT_DARK: Color = hex(0x8f7753);
    pub const PLAZA_STONE: Color = hex(0xd6c8ae);
    pub const PLAZA_STONE_ALT: Color = hex(0xc9b99c);
    pub const PLAZA_CONCRETE: Color = hex(0xa9a9a5);
    pub const PLAZA_CONCRETE_ALT: Color = hex(0x9c9d9a);
    pub const PARK_PAVING: Color = hex(0xcdbfa4);
    pub const PATH_PAVING: Color = hex(0xd3c5a9);
    pub const BRIDGE_STONE: Color = hex(0xbfb3a0);
    pub const BRIDGE_STONE_DARK: Color = hex(0xa39784);
    pub const BRIDGE_CONCRETE: Color = hex(0xb5b6b2);
    pub const BRIDGE_STEEL: Color = hex(0x3d4852);

    // Nature
    pub const GRASS_TINT: Color = hex(0xffffff);
    pub const SOIL: Color = hex(0x5d4632);
    pub const HEDGE: Color = hex(0x2f6b2e);
    pub const TRUNK: Color = hex(0x6b4a32);
    pub const TRUNK_DARK: Color = hex(0x523827);

    // Lamps & metals
    pub const LAMP_POLE: Color = hex(0x26302c);
    pub const LAMP_HEAD: Color = hex(0xffe2a8);
    pub const STEEL_DARK: Color = hex(0x2f3a42);
    pub const GOLD: Color = hex(0xd9b24a);
    pub const WOOD: Color = hex(0x8a5a36);
    pub const WOOD_DARK: Color = hex(0x5e3d25);
    pub const WHITE_TRIM: Color = hex(0xf4f1e8);
    pub const STONE_TRIM: Color = hex(0xd9d2c2);
}
