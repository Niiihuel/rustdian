//! Design System de `rustdian`: tokens, tipografía (`Inter Variable` y `Source Code Pro`)
//! e íconos SVG de Lucide.

pub mod assets;
pub mod scrollbar;
pub mod theme;
mod fade;
mod wheel;

pub use assets::{DRAWN_SVG, ICON_GROUP, INTERFACE_FONT, ICON_OPACITY,
    LoadedFonts, MATH_FONTS, RUSTDIAN_LOGO_PATH, ObsidianIcon, RustdianAssets, load_deferred_fonts, load_fonts, obsidian_icon,
};
pub use scrollbar::{Scrollable, bars_beside, scroll_handle};
pub use theme::{
    AnimationTokens, AppTheme, ColorTokens, NoteMetrics, RadiusTokens, SettingsTokens, ShellTokens, SpacingTokens, ThemeMode,
    TypographyTokens, shadows,
};
pub use fade::fading;
pub use wheel::{bezier, scroll_across};
