//! The notices in the corner of the window (Fase 1 spec, §7).

use std::time::Instant;

use gpui::{Animation, AnimationExt, deferred};

use super::*;

const SHOWN: Duration = Duration::from_secs(4);
const MOVE: Duration = Duration::from_millis(100);

pub(super) struct Notice {
    id: usize,
    text: SharedString,
    /// In green.
    good: bool,
    /// The settings that its button opens.
    settings: Option<settings_ui::Page>,
    leaving: bool,
    since: Instant,
    /// Said in the window with the vaults.
    pub starter: bool,
}

/// Slow at both ends.
fn ease(t: f32) -> f32 {
    if t < 0.5 { 2. * t * t } else { 1. - (2. - 2. * t).powi(2) / 2. }
}

impl AppShell {
    pub(super) fn notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let id = self.notices.last().map_or(0, |notice| notice.id + 1);
        self.notices.push(Notice { id, text: text.into(), good: false, settings: None, leaving: false, since: Instant::now(), starter: false });
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SHOWN).await;
            shell.update(cx, |shell, cx| shell.dismiss_notice(id, cx)).ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn good_news(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice(text, cx);
        self.notices.last_mut().expect("just added").good = true;
    }

    pub(super) fn notice_with_settings(&mut self, text: String, page: settings_ui::Page, cx: &mut Context<Self>) {
        self.notice(text, cx);
        self.notices.last_mut().expect("just added").settings = Some(page);
    }

    fn dismiss_notice(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(notice) = self.notices.iter_mut().find(|notice| notice.id == id && !notice.leaving) else { return };
        notice.leaving = true;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(MOVE).await;
            shell
                .update(cx, |shell, cx| {
                    shell.notices.retain(|notice| notice.id != id);
                    cx.notify();
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn notice_texts(&self) -> Vec<String> {
        self.notices.iter().map(|notice| notice.text.to_string()).collect()
    }

    pub(super) fn render_notices(&mut self, starter: bool, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        // What the panels leave to be said.
        if let Some(text) = self.explorer.status_notice.take() {
            self.notice(text, cx);
        }
        if !self.notices.iter().any(|notice| notice.starter == starter) {
            return None;
        }
        let rows = self.notices.iter().filter(|notice| notice.starter == starter).map(|notice| {
            let (id, leaving) = (notice.id, notice.leaving);
            let card = div()
                .id(("notice", id))
                .relative()
                .w(px(300.))
                .px(px(12.))
                .py(px(8.))
                .rounded(theme.radius.m)
                .bg(gpui::hsla(0., 0., 0., 0.9))
                .text_size(theme.typography.ui_small)
                .line_height(px(16.9))
                .text_color(if notice.good { theme.colors.background_modifier_success } else { gpui::rgb(0xFAFAFA).into() })
                .cursor_pointer()
                .occlude()
                .on_click(cx.listener(move |shell, _, _, cx| shell.dismiss_notice(id, cx)))
                .child(notice.text.clone())
                .when_some(notice.settings, |card, page| {
                    let button = div().id("notice-cta").text_color(theme.colors.text_accent).hover(|el| el.text_color(theme.colors.text_accent_hover));
                    card.child(div().flex().mt(px(8.)).child(button.child("Preferencias").on_click(cx.listener(move |shell, _, _, cx| shell.open_settings_page(page, cx)))))
                });
            if !leaving && notice.since.elapsed() > MOVE * 3 {
                return card.into_any_element();
            }
            card.with_animation(("notice-move", id * 2 + usize::from(leaving)), Animation::new(MOVE).with_easing(ease), move |card, t| {
                if leaving { card.opacity(1. - t).top(px(-64. * t)) } else { card.left(px(350. * (1. - t))) }
            })
            .into_any_element()
        });
        let column = div().absolute().top(px(if starter { 38. } else { 32. })).right(px(10.)).flex().flex_col().gap(px(10.)).children(rows.collect::<Vec<_>>());
        Some(deferred(column).with_priority(5).into_any_element())
    }
}
