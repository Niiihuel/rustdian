//! Re-exportación del módulo `AppTheme` y tokens del Design System.
//!
//! La implementación tipada vive en `rustdian-theme::theme` para compartirse
//! entre todos los crates del workspace.

#[allow(unused_imports)]
pub use rustdian_theme::theme::{
    AppTheme, ColorTokens, RadiusTokens, ShellTokens, SpacingTokens, ThemeMode, TypographyTokens,
};
