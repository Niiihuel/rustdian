//! Vista temporal de verificación visual para Fase 0 ("Design System Showcase").
//!
//! Renderiza paleta Dark/Light, tipografía (`Inter Variable` + `Source Code Pro`),
//! espaciados, radios, medidas del shell e íconos SVG de Lucide
//! utilizando exclusivamente tokens de `AppTheme`.

use gpui::{
    Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use rustdian_theme::{ObsidianIcon, obsidian_icon};

use crate::theme::{AppTheme, ThemeMode};

pub struct DesignSystemShowcase {
    loaded_font_faces: usize,
}

impl DesignSystemShowcase {
    pub fn new(loaded_font_faces: usize) -> Self {
        Self { loaded_font_faces }
    }

    fn toggle_theme(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.global_mut::<AppTheme>().toggle_mode();
        cx.notify();
    }

    fn render_section_header(
        title: &'static str,
        subtitle: &'static str,
        theme: &AppTheme,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(theme.spacing.size_2_1)
            .pb(theme.spacing.size_4_2)
            .border_b(theme.shell.divider_width)
            .border_color(theme.colors.divider_color)
            .child(
                div()
                    .text_size(theme.typography.ui_large)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_normal)
                    .child(title),
            )
            .child(
                div()
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_muted)
                    .child(subtitle),
            )
    }

    fn render_color_swatch(
        token_name: &'static str,
        hex_label: &'static str,
        color: Hsla,
        theme: &AppTheme,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(180.0))
            .p(theme.spacing.size_4_2)
            .gap(theme.spacing.size_4_2)
            .rounded(theme.radius.m)
            .bg(theme.colors.background_secondary)
            .border_1()
            .border_color(theme.colors.background_modifier_border)
            .child(
                div()
                    .h(px(40.0))
                    .w_full()
                    .rounded(theme.radius.s)
                    .bg(color)
                    .border_1()
                    .border_color(theme.colors.background_modifier_border_hover),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.spacing.size_2_1)
                    .child(
                        div()
                            .font_family(theme.typography.font_monospace.clone())
                            .text_size(theme.typography.ui_smaller)
                            .text_color(theme.colors.text_normal)
                            .child(token_name),
                    )
                    .child(
                        div()
                            .font_family(theme.typography.font_monospace.clone())
                            .text_size(theme.typography.ui_smaller)
                            .text_color(theme.colors.text_faint)
                            .child(hex_label),
                    ),
            )
    }

    fn render_spacing_row(
        label: &'static str,
        px_label: &'static str,
        size: Pixels,
        theme: &AppTheme,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(theme.spacing.size_4_3)
            .child(
                div()
                    .w(px(110.0))
                    .font_family(theme.typography.font_monospace.clone())
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .w(px(44.0))
                    .font_family(theme.typography.font_monospace.clone())
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_faint)
                    .child(px_label),
            )
            .child(
                div()
                    .h(px(12.0))
                    .w(size)
                    .rounded(theme.radius.s)
                    .bg(theme.colors.interactive_accent),
            )
    }

    fn render_radius_card(
        label: &'static str,
        px_label: &'static str,
        radius: Pixels,
        theme: &AppTheme,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .h(px(84.0))
            .gap(theme.spacing.size_2_2)
            .rounded(radius)
            .bg(theme.colors.background_secondary)
            .border_1()
            .border_color(theme.colors.background_modifier_border_hover)
            .child(
                div()
                    .font_family(theme.typography.font_monospace.clone())
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_normal)
                    .child(label),
            )
            .child(
                div()
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_muted)
                    .child(px_label),
            )
    }

    fn render_shell_metric(
        label: &'static str,
        value: &'static str,
        note: &'static str,
        theme: &AppTheme,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(theme.spacing.size_2_1)
            .p(theme.spacing.size_4_3)
            .rounded(theme.radius.m)
            .bg(theme.colors.background_secondary)
            .border_1()
            .border_color(theme.colors.background_modifier_border)
            .child(
                div()
                    .font_family(theme.typography.font_monospace.clone())
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_accent)
                    .child(label),
            )
            .child(
                div()
                    .text_size(theme.typography.ui_large)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_normal)
                    .child(value),
            )
            .child(
                div()
                    .text_size(theme.typography.ui_smaller)
                    .text_color(theme.colors.text_muted)
                    .child(note),
            )
    }
}

impl Render for DesignSystemShowcase {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let is_dark = theme.mode == ThemeMode::Dark;

        let swatches: Vec<(&'static str, &'static str, Hsla)> = vec![
            (
                "--background-primary",
                if is_dark { "#1C1C1C" } else { "#FFFFFF" },
                theme.colors.background_primary,
            ),
            (
                "--background-primary-alt",
                if is_dark { "#232323" } else { "#FAFAFA" },
                theme.colors.background_primary_alt,
            ),
            (
                "--background-secondary",
                if is_dark { "#282828" } else { "#F6F6F6" },
                theme.colors.background_secondary,
            ),
            (
                "--background-secondary-alt",
                if is_dark { "#333333" } else { "#FCFCFC" },
                theme.colors.background_secondary_alt,
            ),
            (
                "--background-modifier-hover",
                if is_dark { "white 6.7%" } else { "black 6.7%" },
                theme.colors.background_modifier_hover,
            ),
            (
                "--background-modifier-active-hover",
                "accent 10%",
                theme.colors.background_modifier_active_hover,
            ),
            (
                "--divider-color",
                if is_dark { "#333333" } else { "#E4E4E4" },
                theme.colors.divider_color,
            ),
            (
                "--text-normal",
                if is_dark { "#DADADA" } else { "#222222" },
                theme.colors.text_normal,
            ),
            (
                "--text-muted",
                if is_dark { "#B3B3B3" } else { "#5C5C5C" },
                theme.colors.text_muted,
            ),
            (
                "--text-faint",
                if is_dark { "#666666" } else { "#ABABAB" },
                theme.colors.text_faint,
            ),
            (
                "--interactive-normal",
                if is_dark { "#333333" } else { "#FFFFFF" },
                theme.colors.interactive_normal,
            ),
            (
                "--interactive-hover",
                if is_dark { "#3F3F3F" } else { "#FAFAFA" },
                theme.colors.interactive_hover,
            ),
            (
                "--interactive-accent",
                if is_dark {
                    "hsl(258, 88%, 66%)"
                } else {
                    "hsl(257, 89%, 71%)"
                },
                theme.colors.interactive_accent,
            ),
            (
                "--interactive-accent-hover",
                "hsl(255, 90%, 76%)",
                theme.colors.interactive_accent_hover,
            ),
            (
                "--text-accent",
                if is_dark {
                    "hsl(255, 90%, 76%)"
                } else {
                    "hsl(258, 88%, 66%)"
                },
                theme.colors.text_accent,
            ),
        ];

        let toggle_icon = if is_dark {
            ObsidianIcon::Sun
        } else {
            ObsidianIcon::Moon
        };
        let toggle_label = if is_dark {
            "Cambiar a Light"
        } else {
            "Cambiar a Dark"
        };

        let hover_bg = theme.colors.background_modifier_hover;
        let accent_hover = theme.colors.interactive_accent_hover;

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.colors.background_primary)
            .text_color(theme.colors.text_normal)
            .font_family(theme.typography.font_interface.clone())
            // Header bar (exact --header-height: 40px)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .h(theme.shell.header_height)
                    .px(theme.spacing.size_4_4)
                    .bg(theme.colors.background_secondary)
                    .border_b(theme.shell.divider_width)
                    .border_color(theme.colors.divider_color)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.spacing.size_4_2)
                            .child(obsidian_icon(
                                ObsidianIcon::Vault,
                                theme.shell.icon_m,
                                theme.colors.text_accent,
                            ))
                            .child(
                                div()
                                    .text_size(theme.typography.ui_medium)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("rustdian — Design System Showcase (Fase 0)"),
                            )
                            .child(
                                div()
                                    .px(theme.spacing.size_4_2)
                                    .py(theme.spacing.size_2_1)
                                    .rounded(theme.radius.s)
                                    .bg(theme.colors.background_modifier_active_hover)
                                    .text_size(theme.typography.ui_smaller)
                                    .text_color(theme.colors.text_accent)
                                    .child(format!("ThemeMode::{}", theme.mode.label())),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-theme-button")
                            .flex()
                            .items_center()
                            .gap(theme.spacing.size_4_2)
                            .px(theme.spacing.size_4_3)
                            .py(theme.spacing.size_2_2)
                            .rounded(theme.radius.s)
                            .bg(theme.colors.interactive_accent)
                            .text_color(theme.colors.text_on_accent)
                            .text_size(theme.typography.ui_small)
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(move |style| style.bg(accent_hover))
                            .on_click(cx.listener(|this, _event, window, cx| {
                                this.toggle_theme(window, cx);
                            }))
                            .child(obsidian_icon(
                                toggle_icon,
                                theme.shell.icon_s,
                                theme.colors.text_on_accent,
                            ))
                            .child(toggle_label),
                    ),
            )
            // Scrollable Showcase Content
            .child(
                div()
                    .id("showcase-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p(theme.spacing.size_4_6)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap(theme.spacing.size_4_8)
                            .pb(theme.spacing.size_4_8)
                            // Section 1: Colors
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .w_full()
                                    .gap(theme.spacing.size_4_4)
                                    .child(Self::render_section_header(
                                        "1. Paleta de Colores (Dark & Light)",
                                        "Tokens extraídos de Obsidian 1.15.1 app.css vía rea",
                                        &theme,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .w_full()
                                            .gap(theme.spacing.size_4_3)
                                            .children(swatches.chunks(5).map(|row| {
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .w_full()
                                                    .gap(theme.spacing.size_4_3)
                                                    .children(row.iter().copied().map(
                                                        |(name, hex, color)| {
                                                            Self::render_color_swatch(
                                                                name, hex, color, &theme,
                                                            )
                                                        },
                                                    ))
                                            })),
                                    ),
                            )
                            // Section 2: Typography
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .w_full()
                                    .gap(theme.spacing.size_4_4)
                                    .child(Self::render_section_header(
                                        "2. Tipografía (extraída de obsidian.asar)",
                                        "Inter Variable (--font-interface / --font-text) + Source Code Pro (--font-monospace)",
                                        &theme,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .w_full()
                                            .gap(theme.spacing.size_4_3)
                                            .p(theme.spacing.size_4_4)
                                            .rounded(theme.radius.m)
                                            .bg(theme.colors.background_secondary)
                                            .border_1()
                                            .border_color(theme.colors.background_modifier_border)
                                            .child(
                                                div()
                                                    .text_size(theme.typography.ui_large)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child("--font-ui-large (20px) — Título principal de vista"),
                                            )
                                            .child(
                                                div()
                                                    .font_family(theme.typography.font_text.clone())
                                                    .text_size(theme.typography.text_size)
                                                    .child("--font-text-size (16px) — Texto base del editor Markdown y cuerpo de nota."),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.typography.ui_medium)
                                                    .child("--font-ui-medium (15px) — Subtítulos, modales y encabezados de paneles."),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.typography.ui_small)
                                                    .text_color(theme.colors.text_muted)
                                                    .child("--font-ui-small (13px) — Ítems de navegación, tabs y controles estándar."),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.typography.ui_smaller)
                                                    .text_color(theme.colors.text_faint)
                                                    .child("--font-ui-smaller (12px) — Metadatos, badges y barra de estado."),
                                            )
                                            .child(
                                                div()
                                                    .p(theme.spacing.size_4_3)
                                                    .rounded(theme.radius.s)
                                                    .bg(theme.colors.background_primary)
                                                    .border_1()
                                                    .border_color(theme.colors.divider_color)
                                                    .font_family(theme.typography.font_monospace.clone())
                                                    .text_size(theme.typography.ui_small)
                                                    .text_color(theme.colors.text_accent)
                                                    .child("--font-monospace (Source Code Pro 13px): fn open_vault(path: &Path) -> Result<Vault> { ... }"),
                                            ),
                                    ),
                            )
                            // Section 3: Spacing, Radii & Shell Dimensions
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .w_full()
                                    .gap(theme.spacing.size_4_4)
                                    .child(Self::render_section_header(
                                        "3. Espaciados, Radios y Medidas del Shell",
                                        "Escala --size-2-1..--size-4-16, --radius-s/m/l/xl y geometría del workspace",
                                        &theme,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .w_full()
                                            .gap(theme.spacing.size_4_2)
                                            .p(theme.spacing.size_4_4)
                                            .rounded(theme.radius.m)
                                            .bg(theme.colors.background_secondary)
                                            .border_1()
                                            .border_color(theme.colors.background_modifier_border)
                                            .child(Self::render_spacing_row("--size-2-1", "2px", theme.spacing.size_2_1, &theme))
                                            .child(Self::render_spacing_row("--size-2-2", "4px", theme.spacing.size_2_2, &theme))
                                            .child(Self::render_spacing_row("--size-2-3", "6px", theme.spacing.size_2_3, &theme))
                                            .child(Self::render_spacing_row("--size-4-2", "8px", theme.spacing.size_4_2, &theme))
                                            .child(Self::render_spacing_row("--size-4-3", "12px", theme.spacing.size_4_3, &theme))
                                            .child(Self::render_spacing_row("--size-4-4", "16px", theme.spacing.size_4_4, &theme))
                                            .child(Self::render_spacing_row("--size-4-6", "24px", theme.spacing.size_4_6, &theme))
                                            .child(Self::render_spacing_row("--size-4-8", "32px", theme.spacing.size_4_8, &theme))
                                            .child(Self::render_spacing_row("--size-4-12", "48px", theme.spacing.size_4_12, &theme))
                                            .child(Self::render_spacing_row("--size-4-16", "64px", theme.spacing.size_4_16, &theme)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .w_full()
                                            .gap(theme.spacing.size_4_3)
                                            .child(Self::render_radius_card("--radius-s", "4px", theme.radius.s, &theme))
                                            .child(Self::render_radius_card("--radius-m", "8px", theme.radius.m, &theme))
                                            .child(Self::render_radius_card("--radius-l", "12px", theme.radius.l, &theme))
                                            .child(Self::render_radius_card("--radius-xl", "24px", theme.radius.xl, &theme)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .w_full()
                                            .gap(theme.spacing.size_4_3)
                                            .child(Self::render_shell_metric(
                                                "--header-height",
                                                "40px",
                                                ".view-header (pad 0 12px)",
                                                &theme,
                                            ))
                                            .child(Self::render_shell_metric(
                                                "--ribbon-width",
                                                "44px",
                                                ".workspace-ribbon",
                                                &theme,
                                            ))
                                            .child(Self::render_shell_metric(
                                                "--divider-width",
                                                "1px",
                                                "hover: 3px (--divider-width-hover)",
                                                &theme,
                                            ))
                                            .child(Self::render_shell_metric(
                                                "status-bar-height",
                                                "26px",
                                                "min 18px + 4px pad vertical",
                                                &theme,
                                            )),
                                    ),
                            )
                            // Section 4: Lucide icons
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .w_full()
                                    .gap(theme.spacing.size_4_4)
                                    .child(Self::render_section_header(
                                        "4. Íconos SVG de Lucide",
                                        "Recursos embebidos y renderizados con GPUI",
                                        &theme,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .w_full()
                                            .gap(theme.spacing.size_4_3)
                                            .children(ObsidianIcon::ALL.chunks(5).enumerate().map(
                                                |(row_idx, row)| {
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .w_full()
                                                        .gap(theme.spacing.size_4_3)
                                                        .children(row.iter().copied().enumerate().map(
                                                            |(col_idx, icon)| {
                                                                let idx = row_idx * 5 + col_idx;
                                                                let icon_color = theme.colors.icon_color;
                                                                let icon_focused = theme.colors.icon_color_focused;
                                                                div()
                                                                    .id(("obsidian-icon-tile", idx))
                                                                    .flex()
                                                                    .flex_col()
                                                                    .flex_1()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .h(px(76.0))
                                                                    .px(theme.spacing.size_4_2)
                                                                    .gap(theme.spacing.size_4_2)
                                                                    .rounded(theme.radius.m)
                                                                    .bg(theme.colors.background_secondary)
                                                                    .border_1()
                                                                    .border_color(theme.colors.background_modifier_border)
                                                                    .text_color(icon_color)
                                                                    .hover(move |style| {
                                                                        style.bg(hover_bg).text_color(icon_focused)
                                                                    })
                                                                    .child(obsidian_icon(
                                                                        icon,
                                                                        theme.shell.icon_l,
                                                                        theme.colors.text_normal,
                                                                    ))
                                                                    .child(
                                                                        div()
                                                                            .font_family(theme.typography.font_monospace.clone())
                                                                            .text_size(theme.typography.ui_smaller)
                                                                            .text_color(theme.colors.text_muted)
                                                                            .whitespace_nowrap()
                                                                            .child(icon.name()),
                                                                    )
                                                            },
                                                        ))
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
            // Status bar (exact 26px effective height)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .h(theme.shell.status_bar_height)
                    .px(theme.spacing.size_4_3)
                    .bg(theme.colors.background_secondary)
                    .border_t(theme.shell.divider_width)
                    .border_color(theme.colors.divider_color)
                    .text_size(theme.typography.ui_smaller)
                    .line_height(px(14.0))
                    .text_color(theme.colors.text_muted)
                    .child(format!(
                        "Fuentes Obsidian: {} ({} / {})",
                        self.loaded_font_faces,
                        theme.typography.font_interface,
                        theme.typography.font_monospace
                    ))
                    .child(format!(
                        "Íconos Obsidian: {} · Modo: {}",
                        ObsidianIcon::ALL.len(),
                        theme.mode.label()
                    )),
            )
    }
}
