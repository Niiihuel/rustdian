//! Tokens del Design System de `rustdian` extraídos mediante `rea`.
//!
//! Todos los valores numéricos, colores y medidas provienen exactamente de
//! `docs/specs/fase-0-design-system.md` y `docs/specs/fase-1-app-shell.md`
//! (Obsidian 1.15.1 `app.css` y `app.js`).

use std::time::Duration;

use gpui::{BoxShadow, Global, Hsla, black, point, Pixels, SharedString, hsla, px, rgb};

use crate::assets::LoadedFonts;

/// Modo de tema soportado por `AppTheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

/// Paleta semántica de colores en `gpui::Hsla`.
#[derive(Debug, Clone)]
pub struct ColorTokens {
    pub background_primary: Hsla,
    pub background_primary_alt: Hsla,
    pub background_secondary: Hsla,
    pub background_secondary_alt: Hsla,
    pub background_modifier_hover: Hsla,
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_active: Hsla,
    pub background_modifier_active_hover: Hsla,
    pub background_modifier_border: Hsla,
    pub background_modifier_border_hover: Hsla,
    pub background_modifier_border_focus: Hsla,
    pub background_modifier_form_field: Hsla,
    pub background_modifier_error: Hsla,
    pub background_modifier_success: Hsla,
    pub text_warning: Hsla,

    pub ribbon_background_collapsed: Hsla,
    pub tab_divider_color: Hsla,
    pub tooltip_background: Hsla,
    pub tooltip_text: Hsla,
    pub indentation_guide_color: Hsla,
    pub modal_backdrop_color: Hsla,

    pub text_normal: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub text_on_accent: Hsla,
    pub text_accent: Hsla,
    pub text_accent_hover: Hsla,

    pub divider_color: Hsla,
    pub divider_color_hover: Hsla,

    pub interactive_normal: Hsla,
    pub interactive_hover: Hsla,
    /// `--color-accent`, as chosen.
    pub color_accent: Hsla,
    pub interactive_accent: Hsla,
    pub interactive_accent_hover: Hsla,

    pub icon_color: Hsla,
    pub icon_color_hover: Hsla,
    pub icon_color_active: Hsla,
    pub icon_color_focused: Hsla,

    // Tokens de sintaxis y editor (`--code-*`, `--blockquote-*`, `--hr-*`)
    pub code_background: Hsla,
    pub syntax_keyword: Hsla,
    pub syntax_string: Hsla,
    pub syntax_comment: Hsla,
    pub syntax_function: Hsla,
    pub syntax_property: Hsla,
    pub syntax_value: Hsla,
    pub syntax_operator: Hsla,
    pub syntax_important: Hsla,
    pub selection_background: Hsla,
    /// `--caret-color: var(--text-normal)` (`app.css`)
    pub caret_color: Hsla,
    /// `--highlight-background` (`--color-yellow` translúcido para coincidencias de búsqueda/fuzzy)
    pub highlight_background: Hsla,
}

impl ColorTokens {
    /// Tokens exactos de `.theme-dark` (`app.css`).
    pub fn dark(accent: [f32; 3]) -> Self {
        let shade = |hue: f32, saturation: f32, lightness: f32, alpha| {
            hsl_deg(accent[0] + hue, accent[1] * saturation, accent[2] * lightness, alpha)
        };
        let accent = shade(0.0, 1.0, 1.0, 1.0);
        let accent_1 = shade(-3.0, 1.02, 1.15, 1.0);
        let accent_2 = shade(-5.0, 1.05, 1.29, 1.0);

        let background_primary: Hsla = rgb(0x1C1C1C).into();
        let background_modifier_border: Hsla = rgb(0x333333).into();
        let background_modifier_border_hover: Hsla = rgb(0x3F3F3F).into();
        let text_normal: Hsla = rgb(0xDADADA).into();
        let text_muted: Hsla = rgb(0xB3B3B3).into();

        Self {
            background_primary,
            background_primary_alt: rgb(0x232323).into(),
            background_secondary: rgb(0x282828).into(),
            background_secondary_alt: rgb(0x333333).into(),
            // color-mix(in oklch, white 6.7%, transparent)
            background_modifier_hover: hsla(0.0, 0.0, 1.0, 0.067),
            scrollbar_thumb: hsla(0.0, 0.0, 1.0, 0.1),
            scrollbar_thumb_active: hsla(0.0, 0.0, 1.0, 0.2),
            // color-mix(in oklch, var(--interactive-accent) 10%, transparent)
            background_modifier_active_hover: shade(0.0, 1.0, 1.0, 0.10),
            background_modifier_border,
            background_modifier_border_hover,
            background_modifier_border_focus: rgb(0x555555).into(),
            background_modifier_form_field: rgb(0x2E2E2E).into(),
            // --color-red in .theme-dark
            background_modifier_error: rgb(0xFB464C).into(),
            background_modifier_success: rgb(0x44CF6E).into(),
            text_warning: rgb(0xE9973F).into(),

            ribbon_background_collapsed: background_primary,
            tab_divider_color: background_modifier_border_hover,
            // --background-modifier-message: color-mix(in oklch, black 90%, transparent)
            tooltip_background: hsla(0.0, 0.0, 0.0, 0.90),
            tooltip_text: rgb(0xFAFAFA).into(),
            // --nav-indentation-guide-color: color-mix(in oklch, white 12%, transparent)
            indentation_guide_color: hsla(0.0, 0.0, 1.0, 0.12),
            // --nav-item-background-selected: color-mix(in oklch, var(--color-accent) 15%, transparent)
            modal_backdrop_color: hsla(0.0, 0.0, 10.0 / 255.0, 0.34),

            text_normal,
            text_muted,
            text_faint: rgb(0x666666).into(),
            text_on_accent: rgb(0xFFFFFF).into(),
            text_accent: accent_1,
            text_accent_hover: accent_2,

            divider_color: background_modifier_border,
            divider_color_hover: accent,

            interactive_normal: rgb(0x333333).into(),
            interactive_hover: rgb(0x3F3F3F).into(),
            color_accent: accent,
            interactive_accent: accent,
            interactive_accent_hover: accent_1,

            icon_color: text_muted.alpha(crate::assets::ICON_OPACITY),
            icon_color_hover: text_muted,
            icon_color_active: accent_1,
            icon_color_focused: text_normal,

            code_background: rgb(0x232323).into(),
            syntax_keyword: rgb(0xFA99CD).into(),
            syntax_string: rgb(0x44CF6E).into(),
            syntax_comment: rgb(0x666666).into(),
            syntax_function: rgb(0xE0DE71).into(),
            syntax_property: rgb(0x53DFDD).into(),
            syntax_value: rgb(0xA882FF).into(),
            syntax_operator: rgb(0xFB464C).into(),
            syntax_important: rgb(0xE9973F).into(),
            selection_background: shade(0.0, 1.0, 1.0, 0.33),
            caret_color: text_normal,
            // color-mix(in oklch, #E0DE71 35%, transparent)
            highlight_background: hsl_deg(59.0, 65.0, 66.0, 0.30),
        }
    }

    /// Tokens exactos de `.theme-light` (`app.css`).
    pub fn light(accent: [f32; 3]) -> Self {
        let shade = |hue: f32, saturation: f32, lightness: f32, alpha| {
            hsl_deg(accent[0] + hue, accent[1] * saturation, accent[2] * lightness, alpha)
        };
        let accent = shade(0.0, 1.0, 1.0, 1.0);
        let accent_1 = shade(-1.0, 1.01, 1.075, 1.0);
        let accent_2 = shade(-3.0, 1.02, 1.15, 1.0);

        let background_primary: Hsla = rgb(0xFFFFFF).into();
        let background_modifier_border: Hsla = rgb(0xE4E4E4).into();
        let background_modifier_border_hover: Hsla = rgb(0xDADADA).into();
        let text_normal: Hsla = rgb(0x222222).into();
        let text_muted: Hsla = rgb(0x5C5C5C).into();

        Self {
            background_primary,
            background_primary_alt: rgb(0xFAFAFA).into(),
            background_secondary: rgb(0xF6F6F6).into(),
            background_secondary_alt: rgb(0xFCFCFC).into(),
            // color-mix(in oklch, black 6.7%, transparent)
            background_modifier_hover: hsla(0.0, 0.0, 0.0, 0.067),
            scrollbar_thumb: hsla(0.0, 0.0, 0.0, 0.1),
            scrollbar_thumb_active: hsla(0.0, 0.0, 0.0, 0.2),
            // color-mix(in oklch, var(--interactive-accent) 10%, transparent)
            background_modifier_active_hover: shade(-1.0, 1.01, 1.075, 0.10),
            background_modifier_border,
            background_modifier_border_hover,
            background_modifier_border_focus: rgb(0xBDBDBD).into(),
            background_modifier_form_field: rgb(0xFFFFFF).into(),
            // --color-red in .theme-light
            background_modifier_error: rgb(0xE93147).into(),
            background_modifier_success: rgb(0x08B94E).into(),
            text_warning: rgb(0xEC7500).into(),

            ribbon_background_collapsed: background_primary,
            tab_divider_color: background_modifier_border_hover,
            tooltip_background: hsla(0.0, 0.0, 0.0, 0.90),
            tooltip_text: rgb(0xFAFAFA).into(),
            // --nav-indentation-guide-color: color-mix(in oklch, black 12%, transparent)
            indentation_guide_color: hsla(0.0, 0.0, 0.0, 0.12),
            // --nav-item-background-selected: color-mix(in oklch, var(--color-accent) 15%, transparent)
            modal_backdrop_color: hsla(0.0, 0.0, 220.0 / 255.0, 0.34),

            text_normal,
            text_muted,
            text_faint: rgb(0xABABAB).into(),
            text_on_accent: rgb(0xFFFFFF).into(),
            text_accent: accent,
            text_accent_hover: accent_2,

            divider_color: background_modifier_border,
            divider_color_hover: accent_1,

            interactive_normal: rgb(0xFFFFFF).into(),
            interactive_hover: rgb(0xFAFAFA).into(),
            color_accent: accent,
            interactive_accent: accent_1,
            interactive_accent_hover: accent_2,

            icon_color: text_muted.alpha(crate::assets::ICON_OPACITY),
            icon_color_hover: text_muted,
            icon_color_active: accent,
            icon_color_focused: text_normal,

            code_background: rgb(0xFAFAFA).into(),
            syntax_keyword: rgb(0xD53984).into(),
            syntax_string: rgb(0x08B94E).into(),
            syntax_comment: rgb(0xABABAB).into(),
            syntax_function: rgb(0xE0AC00).into(),
            syntax_property: rgb(0x00BFBC).into(),
            syntax_value: rgb(0x7852EE).into(),
            syntax_operator: rgb(0xE93147).into(),
            syntax_important: rgb(0xEC7500).into(),
            selection_background: shade(-1.0, 1.01, 1.075, 0.20),
            caret_color: text_normal,
            // color-mix(in oklch, #E0AC00 30%, transparent)
            highlight_background: hsl_deg(46.0, 100.0, 44.0, 0.28),
        }
    }
}

/// Tokens tipográficos (`--font-interface`, `--font-text`, `--font-monospace`, `--font-ui-*`).
#[derive(Debug, Clone)]
pub struct TypographyTokens {
    pub font_interface: SharedString,
    pub font_text: SharedString,
    pub font_monospace: SharedString,

    pub ui_smaller: Pixels,
    pub ui_small: Pixels,
    pub ui_medium: Pixels,
    pub ui_large: Pixels,
    pub text_size: Pixels,

    pub line_height_normal: f32,
    pub line_height_tight: f32,
}

impl Default for TypographyTokens {
    fn default() -> Self {
        Self {
            font_interface: "Inter Variable".into(),
            font_text: "Inter Variable".into(),
            font_monospace: "Source Code Pro".into(),
            ui_smaller: px(12.0),
            ui_small: px(13.0),
            ui_medium: px(15.0),
            ui_large: px(20.0),
            text_size: px(16.0),
            line_height_normal: 1.5,
            line_height_tight: 1.3,
        }
    }
}

/// Escala de espaciados (`--size-2-1` a `--size-4-18`).
#[derive(Debug, Clone, Copy)]
pub struct SpacingTokens {
    pub size_2_1: Pixels,
    pub size_2_2: Pixels,
    pub size_2_3: Pixels,
    pub size_4_1: Pixels,
    pub size_4_2: Pixels,
    pub size_4_3: Pixels,
    pub size_4_4: Pixels,
    pub size_4_5: Pixels,
    pub size_4_6: Pixels,
    pub size_4_8: Pixels,
    pub size_4_9: Pixels,
    pub size_4_10: Pixels,
    pub size_4_12: Pixels,
    pub size_4_16: Pixels,
    pub size_4_18: Pixels,
}

impl Default for SpacingTokens {
    fn default() -> Self {
        Self {
            size_2_1: px(2.0),
            size_2_2: px(4.0),
            size_2_3: px(6.0),
            size_4_1: px(4.0),
            size_4_2: px(8.0),
            size_4_3: px(12.0),
            size_4_4: px(16.0),
            size_4_5: px(20.0),
            size_4_6: px(24.0),
            size_4_8: px(32.0),
            size_4_9: px(36.0),
            size_4_10: px(40.0),
            size_4_12: px(48.0),
            size_4_16: px(64.0),
            size_4_18: px(72.0),
        }
    }
}

/// Radios de borde (`--radius-s`, `--radius-m`, `--radius-l`, `--radius-xl`, `--input-radius`).
#[derive(Debug, Clone, Copy)]
pub struct RadiusTokens {
    pub s: Pixels,
    pub input: Pixels,
    pub m: Pixels,
    pub l: Pixels,
    pub xl: Pixels,
}

impl Default for RadiusTokens {
    fn default() -> Self {
        Self {
            s: px(4.0),
            input: px(5.0),
            m: px(8.0),
            l: px(12.0),
            xl: px(24.0),
        }
    }
}

/// Medidas base del shell, sidebars, pestañas, starter e íconos.
#[derive(Debug, Clone, Copy)]
pub struct ShellTokens {
    pub header_height: Pixels,
    /// `.view-header` ends up lower than its `--header-height`, border included.
    pub view_header_height: Pixels,
    pub titlebar_height: Pixels,
    pub ribbon_width: Pixels,
    pub divider_width: Pixels,
    pub divider_width_hover: Pixels,
    /// Altura efectiva de `.status-bar` (`min-height: 18px` + `padding: 4px` arriba/abajo).
    pub status_bar_height: Pixels,
    pub status_bar_min_content_height: Pixels,

    pub sidebar_default_width: Pixels,
    pub sidebar_min_width: Pixels,
    pub sidebar_collapse_threshold: Pixels,

    pub tab_width: Pixels,
    pub tab_max_width: Pixels,
    pub tab_radius_active: Pixels,
    pub tab_curve: Pixels,
    pub clickable_icon_radius: Pixels,
    pub window_control_icon: Pixels,

    pub input_height: Pixels,

    pub icon_xs: Pixels,
    pub icon_s: Pixels,
    pub icon_m: Pixels,
    pub icon_l: Pixels,
    pub icon_xl: Pixels,

    pub nav_indent_margin: Pixels,
    pub nav_indent_padding: Pixels,
    pub collapse_icon_size: Pixels,
    pub modal_max_width: Pixels,
    /// Ancho máximo de lectura/edición (`--file-line-width: 700px`).
    pub file_line_width: Pixels,
    /// Ancho del modal `.prompt` (`--prompt-width: 700px`).
    pub prompt_width: Pixels,
    /// Altura del input `.prompt-input` (`--prompt-input-height: 40px`).
    pub prompt_input_height: Pixels,
}

impl Default for ShellTokens {
    fn default() -> Self {
        Self {
            header_height: px(40.0),
            view_header_height: px(38.2),
            titlebar_height: px(30.0),
            ribbon_width: px(44.0),
            divider_width: px(1.0),
            divider_width_hover: px(3.0),
            // With its upper border.
            status_bar_height: px(27.0),
            status_bar_min_content_height: px(18.0),

            sidebar_default_width: px(300.0),
            sidebar_min_width: px(200.0),
            sidebar_collapse_threshold: px(50.0),

            tab_width: px(200.0),
            tab_max_width: px(320.0),
            tab_radius_active: px(10.0),
            tab_curve: px(10.0),
            clickable_icon_radius: px(4.0),
            window_control_icon: px(12.0),

            input_height: px(30.0),

            icon_xs: px(14.0),
            icon_s: px(16.0),
            icon_m: px(16.0),
            icon_l: px(18.0),
            icon_xl: px(32.0),

            nav_indent_margin: px(12.0),
            nav_indent_padding: px(4.0),
            collapse_icon_size: px(10.0),
            modal_max_width: px(440.0),
            file_line_width: px(700.0),
            prompt_width: px(700.0),
            prompt_input_height: px(40.0),
        }
    }
}

/// Duraciones de animación exactas extraídas de `--anim-duration-*` (`app.css`).
#[derive(Debug, Clone, Copy)]
pub struct AnimationTokens {
    pub superfast: Duration,
    pub fast: Duration,
    pub moderate: Duration,
    pub slow: Duration,
}

impl Default for AnimationTokens {
    fn default() -> Self {
        Self {
            superfast: Duration::from_millis(70),
            fast: Duration::from_millis(140),
            moderate: Duration::from_millis(300),
            slow: Duration::from_millis(560),
        }
    }
}

/// Dimensiones de Settings y pulido de pestañas (Fase 6).
#[derive(Debug, Clone, Copy)]
pub struct SettingsTokens {
    pub gutter_padding: Pixels,
    pub gutter_digit_width: f32,
    pub base_note_font_size: f32,
}

impl Default for SettingsTokens {
    fn default() -> Self {
        Self {
            gutter_padding: px(8.),
            gutter_digit_width: 0.64,
            base_note_font_size: 16.,
        }
    }
}

/// Escalas tipográficas de notas en edición y lectura.
#[derive(Debug, Clone, Copy)]
pub enum NoteMetrics {
    Heading(u8),
    Body,
    Code,
    /// The properties as they are written.
    Header,
    InlineTitle,
}

/// Obsidian's own accent: hue in degrees, saturation and lightness in percent.
pub const DEFAULT_ACCENT: [f32; 3] = [258.0, 88.0, 66.0];

/// Tema global tipado de `rustdian` con soporte completo para Dark y Light.
#[derive(Debug, Clone)]
pub struct AppTheme {
    pub mode: ThemeMode,
    pub accent: [f32; 3],
    pub colors: ColorTokens,
    pub typography: TypographyTokens,
    pub spacing: SpacingTokens,
    pub radius: RadiusTokens,
    pub shell: ShellTokens,
    pub animations: AnimationTokens,
    pub settings: SettingsTokens,
}

/// Black shadows from (opacity, vertical offset, blur).
pub fn shadows(layers: &[(f32, f32, f32)]) -> Vec<BoxShadow> {
    layers
        .iter()
        .map(|&(alpha, y, blur)| BoxShadow {
            color: black().opacity(alpha),
            offset: point(px(0.), px(y)),
            // GPUI takes the deviation, which in CSS is half of the blur.
            blur_radius: px(blur / 2.),
            spread_radius: px(0.),
        })
        .collect()
}

impl AppTheme {
    /// The same theme with the sizes of a note changed, to draw it larger or smaller.
    pub fn scaled(&self, by: f32) -> Self {
        let mut theme = self.clone();
        let (text, space, radius, shell) = (&mut theme.typography, &mut theme.spacing, &mut theme.radius, &mut theme.shell);
        for size in [
            &mut text.ui_smaller, &mut text.ui_small, &mut text.ui_medium, &mut text.ui_large, &mut text.text_size,
            &mut space.size_2_1, &mut space.size_2_2, &mut space.size_2_3, &mut space.size_4_1, &mut space.size_4_2,
            &mut space.size_4_3, &mut space.size_4_4, &mut space.size_4_5, &mut space.size_4_6, &mut space.size_4_8,
            &mut space.size_4_9, &mut space.size_4_10, &mut space.size_4_12, &mut space.size_4_16, &mut space.size_4_18,
            &mut radius.s, &mut radius.input, &mut radius.m, &mut radius.l, &mut radius.xl,
            &mut shell.icon_xs, &mut shell.icon_s, &mut shell.icon_m, &mut shell.icon_l, &mut shell.icon_xl,
            &mut shell.clickable_icon_radius, &mut shell.collapse_icon_size, &mut theme.settings.gutter_padding,
        ] {
            *size *= by;
        }
        theme
    }

    pub fn dark() -> Self {
        Self::for_mode(ThemeMode::Dark)
    }

    pub fn light() -> Self {
        Self::for_mode(ThemeMode::Light)
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        let colors = match mode {
            ThemeMode::Dark => ColorTokens::dark(DEFAULT_ACCENT),
            ThemeMode::Light => ColorTokens::light(DEFAULT_ACCENT),
        };
        Self {
            mode,
            accent: DEFAULT_ACCENT,
            colors,
            typography: TypographyTokens::default(),
            spacing: SpacingTokens::default(),
            radius: RadiusTokens::default(),
            shell: ShellTokens::default(),
            animations: AnimationTokens::default(),
            settings: SettingsTokens::default(),
        }
    }

    /// `--shadow-s`: menus, suggestions, tooltips and floating panels.
    pub fn shadow_s(&self) -> Vec<BoxShadow> {
        let alphas = match self.mode {
            ThemeMode::Dark => [0.121, 0.179, 0.3],
            ThemeMode::Light => [0.028, 0.042, 0.07],
        };
        shadows(&[(alphas[0], 1., 2.), (alphas[1], 3.4, 6.7), (alphas[2], 15., 30.)])
    }

    /// `--shadow-l`, under windows.
    pub fn modal_shadow(&self) -> Vec<BoxShadow> {
        let last = match self.mode {
            ThemeMode::Dark => (0.2, 30., 90.),
            ThemeMode::Light => (0.1, 15., 30.),
        };
        shadows(&[(0.071, 1.8, 7.3), (0.112, 6.3, 24.7), last])
    }

    /// `--input-shadow` and `--input-shadow-hover`, without their inner line: that one is a border here.
    pub fn button_shadow(&self, hovered: bool) -> Vec<BoxShadow> {
        match (self.mode, hovered) {
            (ThemeMode::Dark, false) => shadows(&[(0.15, 2., 4.), (0.1, 1., 1.5), (0.2, 1., 2.)]),
            (ThemeMode::Dark, true) => shadows(&[(0.3, 2., 3.), (0.2, 1., 1.5), (0.4, 1., 2.)]),
            (ThemeMode::Light, false) => shadows(&[(0.065, 1., 2.)]),
            (ThemeMode::Light, true) => shadows(&[(0.1, 1., 2.)]),
        }
    }

    /// The line inside a button that goes with its shadow.
    pub fn button_edge(&self, hovered: bool) -> Hsla {
        match (self.mode, hovered) {
            (ThemeMode::Dark, false) => gpui::white().opacity(0.05),
            (ThemeMode::Dark, true) => gpui::white().opacity(0.09),
            (ThemeMode::Light, false) => gpui::black().opacity(0.12),
            (ThemeMode::Light, true) => gpui::black().opacity(0.17),
        }
    }

    /// `--slider-thumb-shadow`.
    pub fn thumb_shadow(&self) -> Vec<BoxShadow> {
        shadows(&[(0.1, 0., 2.), (0.1, 2., 6.)])
    }

    pub fn with_fonts(mut self, fonts: &LoadedFonts) -> Self {
        self.typography.font_interface = fonts.interface_family.clone();
        self.typography.font_text = fonts.text_family.clone();
        self.typography.font_monospace = fonts.monospace_family.clone();
        self
    }

    /// `accent` is 0xRRGGBB; `None` is Obsidian's.
    pub fn set_mode(&mut self, mode: ThemeMode, accent: Option<u32>) {
        self.mode = mode;
        self.accent = accent.map_or(DEFAULT_ACCENT, |color| {
            let color = Hsla::from(rgb(color));
            [color.h * 360.0, color.s * 100.0, color.l * 100.0]
        });
        self.colors = match mode {
            ThemeMode::Dark => ColorTokens::dark(self.accent),
            ThemeMode::Light => ColorTokens::light(self.accent),
        };
    }

    pub fn note_metrics(&self, metrics: NoteMetrics) -> (Pixels, Pixels) {
        let (size, height) = match metrics {
            NoteMetrics::Heading(level) => match level {
                1 => (25.888, 31.0656), 2 => (23.392, 28.0704), 3 => (21.088, 27.4144),
                4 => (19.008, 26.6112), 5 => (17.216, 25.824), _ => (16., 24.),
            },
            NoteMetrics::Body => (16., 24.),
            NoteMetrics::Code => (14., 21.),
            NoteMetrics::Header => (14., 24.),
            NoteMetrics::InlineTitle => (25.888, 31.0656),
        };
        let scale = f32::from(self.typography.text_size) / self.settings.base_note_font_size;
        (px(size * scale), px(height * scale))
    }

    pub fn toggle_mode(&mut self) {
        self.set_mode(self.mode.toggle(), None);
    }
}

impl Default for AppTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Global for AppTheme {}

/// Convierte HSL en grados/porcentajes CSS (`0..360`, `0..100`, `0..100`, `0..1`) a `gpui::Hsla`.
fn hsl_deg(hue_degrees: f32, saturation_pct: f32, lightness_pct: f32, alpha: f32) -> Hsla {
    hsla(
        (hue_degrees.rem_euclid(360.0)) / 360.0,
        (saturation_pct / 100.0).clamp(0.0, 1.0),
        (lightness_pct / 100.0).clamp(0.0, 1.0),
        alpha.clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_modes_expose_exact_spec_dimensions() {
        let mut theme = AppTheme::dark();
        assert_eq!(theme.mode, ThemeMode::Dark);
        assert_eq!(theme.shell.header_height, px(40.0));
        assert_eq!(theme.shell.titlebar_height, px(30.0));
        assert_eq!(theme.shell.ribbon_width, px(44.0));
        assert_eq!(theme.shell.divider_width, px(1.0));
        assert_eq!(theme.shell.divider_width_hover, px(3.0));
        assert_eq!(theme.shell.status_bar_height, px(27.0));
        assert_eq!(theme.shell.sidebar_default_width, px(300.0));
        assert_eq!(theme.shell.sidebar_min_width, px(200.0));
        assert_eq!(theme.shell.sidebar_collapse_threshold, px(50.0));

        let dark_bg = theme.colors.background_primary;
        theme.toggle_mode();
        assert_eq!(theme.mode, ThemeMode::Light);
        assert_ne!(theme.colors.background_primary, dark_bg);
    }
}
