//! The colours of the window, in light and dark.

use gpui_kit::{Rgba, WindowAppearance, rgb, rgba};

/// Every colour the window uses.
#[derive(Clone, Copy)]
pub struct Palette {
    pub text: Rgba,
    pub heading: Rgba,
    pub background: Rgba,
    pub border: Rgba,
    pub tile: Rgba,
    pub accent: Rgba,
    pub accent_tint: Rgba,
    pub good: Rgba,
    pub good_tint: Rgba,
    pub bad: Rgba,
    pub bad_tint: Rgba,
    pub warn: Rgba,
}

impl Palette {
    /// The palette for a window with the given appearance.
    pub fn for_appearance(appearance: WindowAppearance) -> Palette {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Palette::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Palette::light(),
        }
    }

    fn light() -> Palette {
        Palette {
            text: rgb(0x6b6375),
            heading: rgb(0x08060d),
            background: rgb(0xffffff),
            border: rgb(0xe5e4e7),
            tile: rgb(0xf8f7fb),
            accent: rgb(0x0060fb),
            accent_tint: rgba(0x0060fb1a),
            good: rgb(0x1a9c5a),
            good_tint: rgba(0x1a9c5a1f),
            bad: rgb(0xd13a3a),
            bad_tint: rgba(0xd13a3a1f),
            warn: rgb(0xb26a00),
        }
    }

    fn dark() -> Palette {
        Palette {
            text: rgb(0x9ca3af),
            heading: rgb(0xf3f4f6),
            background: rgb(0x16171d),
            border: rgb(0x2e303a),
            tile: rgb(0x1f2028),
            accent: rgb(0x5b9dff),
            accent_tint: rgba(0x5b9dff26),
            good: rgb(0x4ade80),
            good_tint: rgba(0x4ade8026),
            bad: rgb(0xf87171),
            bad_tint: rgba(0xf8717126),
            warn: rgb(0xfbbf24),
        }
    }
}
