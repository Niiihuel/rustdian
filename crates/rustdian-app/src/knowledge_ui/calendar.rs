//! The calendar of date properties, designed with the application's own pieces (Fase 5 spec, §10).

use chrono::{Datelike, Days, Local, Months, NaiveDate};

use super::*;

pub(super) const MONTHS: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre",
    "diciembre",
];
const WEEKDAYS: [&str; 7] = ["L", "M", "M", "J", "V", "S", "D"];
const CELL: f32 = 28.0;

pub(in crate::shell) struct Calendar {
    /// The day the keyboard is on. Its month is the one shown.
    pub day: NaiveDate,
    /// Choosing a month of the year instead of a day.
    pub months: bool,
}

pub(in crate::shell) enum CalendarKey {
    Pick(NaiveDate),
    Close,
    Moved,
}

pub(super) fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Dates are stored with four digits for the year.
fn storable(day: Option<NaiveDate>) -> Option<NaiveDate> {
    day.filter(|day| (1..=9999).contains(&day.year()))
}

fn by_months(day: NaiveDate, months: i32) -> Option<NaiveDate> {
    let step = Months::new(months.unsigned_abs());
    storable(if months < 0 { day.checked_sub_months(step) } else { day.checked_add_months(step) })
}

fn by_days(day: NaiveDate, days: i64) -> Option<NaiveDate> {
    let step = Days::new(days.unsigned_abs());
    storable(if days < 0 { day.checked_sub_days(step) } else { day.checked_add_days(step) })
}

/// Six weeks from the Monday on or before the first of the month.
fn weeks(day: NaiveDate) -> Vec<Option<NaiveDate>> {
    let before = i64::from(day.with_day(1).unwrap_or(day).weekday().num_days_from_monday());
    let first = i64::from(day.day0()) + before;
    (0..42).map(|at| by_days(day, at - first)).collect()
}

impl Calendar {
    pub fn new(value: Option<NaiveDate>) -> Self {
        Self { day: value.unwrap_or_else(today), months: false }
    }

    /// The arrows of the header: a month, or a year while choosing the month.
    fn page(&mut self, forward: bool) {
        let step = if self.months { 12 } else { 1 };
        self.day = by_months(self.day, if forward { step } else { -step }).unwrap_or(self.day);
    }

    pub fn key(&mut self, key: &str) -> CalendarKey {
        let moved = match (key, self.months) {
            ("escape" | "enter", true) => {
                self.months = false;
                return CalendarKey::Moved;
            }
            ("enter", false) => return CalendarKey::Pick(self.day),
            ("left", false) => by_days(self.day, -1),
            ("right", false) => by_days(self.day, 1),
            ("up", false) => by_days(self.day, -7),
            ("down", false) => by_days(self.day, 7),
            ("left", true) => by_months(self.day, -1),
            ("right", true) => by_months(self.day, 1),
            ("up", true) => by_months(self.day, -3),
            ("down", true) => by_months(self.day, 3),
            ("pageup" | "pagedown", _) => {
                self.page(key == "pagedown");
                return CalendarKey::Moved;
            }
            _ => return CalendarKey::Close,
        };
        self.day = moved.unwrap_or(self.day);
        CalendarKey::Moved
    }
}

impl AppShell {
    /// The calendar under the date field whose value is `value`.
    pub(super) fn render_calendar(&self, value: Option<NaiveDate>, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let calendar = self.knowledge.calendar.as_ref()?;
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let accent_hover = colors.interactive_accent_hover;
        let today = today();
        // Days and months look the same; `outside` are those of the months around.
        let cell = |id: usize, label: SharedString, chosen: bool, current: bool, outside: bool, focused: bool| {
            div()
                .id(("calendar-cell", id))
                .flex()
                .items_center()
                .justify_center()
                .h(px(CELL))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .text_color(match (chosen, current, outside) {
                    (true, ..) => colors.text_on_accent,
                    (_, true, _) => colors.text_accent,
                    (.., true) => colors.text_faint,
                    _ => colors.text_normal,
                })
                .when(chosen || current, |el| el.font_weight(FontWeight::SEMIBOLD))
                .when(focused && !chosen, |el| el.bg(hover))
                .map(|el| match chosen {
                    true => el.bg(colors.interactive_accent).hover(move |el| el.bg(accent_hover)),
                    false => el.hover(move |el| el.bg(hover)),
                })
                .child(label)
        };
        let grid = if calendar.months {
            let months = (1..=12).filter_map(|month| {
                let first = NaiveDate::from_ymd_opt(calendar.day.year(), month, 1)?;
                let same = |day: NaiveDate| (day.year(), day.month()) == (first.year(), first.month());
                let name: String = MONTHS[first.month0() as usize].chars().take(3).collect();
                let el = cell(month as usize, name.into(), value.is_some_and(same), same(today), false, same(calendar.day));
                Some(el.w(px(CELL * 7. / 3. - 2.)).h(px(44.)).on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(calendar) = &mut shell.knowledge.calendar {
                        *calendar = Calendar { day: first, months: false };
                    }
                    cx.notify();
                })))
            });
            div().flex().flex_wrap().gap(px(2.)).children(months.collect::<Vec<_>>())
        } else {
            let names = WEEKDAYS.map(|name| {
                div().flex().items_center().justify_center().size(px(CELL)).text_color(colors.text_faint).child(name)
            });
            let days = weeks(calendar.day).into_iter().enumerate().map(|(at, day)| {
                let Some(day) = day else { return div().size(px(CELL)).into_any_element() };
                let outside = day.month() != calendar.day.month();
                cell(at, day.day().to_string().into(), value == Some(day), day == today, outside, day == calendar.day)
                    .w(px(CELL))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.pick_date(Some(day), cx)))
                    .into_any_element()
            });
            let days = days.collect::<Vec<_>>();
            div().flex().flex_wrap().children(names).children(days)
        };
        let title = match calendar.months {
            true => calendar.day.year().to_string(),
            false => format!("{} de {}", MONTHS[calendar.day.month0() as usize], calendar.day.year()),
        };
        let page = |id: &'static str, icon, forward: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .child(obsidian_icon(icon, px(16.), colors.icon_color))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(calendar) = &mut shell.knowledge.calendar {
                        calendar.page(forward);
                    }
                    cx.notify();
                }))
        };
        let button = |id: &'static str, label: &'static str, color: Hsla| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(24.))
                .px(px(8.))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .text_color(color)
                .hover(move |el| el.bg(hover))
                .child(label)
        };
        let popup = div()
            .id("calendar")
            .occlude()
            .flex()
            .flex_col()
            .w(px(CELL * 7. + 18.))
            .p(px(8.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border_hover)
            .bg(colors.background_secondary)
            .shadow(theme.shadow_s())
            .font_family(theme.typography.font_interface.clone())
            .text_size(theme.typography.ui_smaller)
            .line_height(px(16.))
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .mb(px(4.))
                    .child(
                        button("calendar-title", "", colors.text_normal)
                            .text_size(theme.typography.ui_small)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title)
                            .on_click(cx.listener(|shell, _, _, cx| {
                                if let Some(calendar) = &mut shell.knowledge.calendar {
                                    calendar.months = !calendar.months;
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(page("calendar-back", ObsidianIcon::ChevronLeft, false, cx))
                    .child(page("calendar-forward", ObsidianIcon::ChevronRight, true, cx)),
            )
            // As tall as six weeks, so that the buttons stay under the pointer.
            .child(div().h(px(CELL * 7.)).child(grid))
            .child(div().h(px(1.)).mx(px(-8.)).mt(px(8.)).mb(px(8.)).bg(colors.background_modifier_border))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        button("calendar-clear", "Borrar", colors.text_muted)
                            .on_click(cx.listener(|shell, _, _, cx| shell.pick_date(None, cx))),
                    )
                    .child(
                        button("calendar-today", "Hoy", colors.text_accent)
                            .on_click(cx.listener(move |shell, _, _, cx| shell.pick_date(Some(today), cx))),
                    ),
            );
        // A press outside only closes it, the field included.
        let outside = div().id("calendar-outside").occlude().size(px(20000.)).on_mouse_down(
            MouseButton::Left,
            cx.listener(|shell, _, _, cx| {
                shell.knowledge.calendar = None;
                cx.stop_propagation();
                cx.notify();
            }),
        );
        let outside = deferred(anchored().position(Point::default()).child(outside)).with_priority(2);
        let popup = deferred(anchored().snap_to_window_with_margin(px(8.)).child(popup)).with_priority(3);
        Some(div().absolute().left_0().top(px(32.)).child(outside).child(popup).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn six_weeks_from_monday() {
        let shown = weeks(day("2026-01-15"));
        assert_eq!((shown.len(), shown[0], shown[41]), (42, Some(day("2025-12-29")), Some(day("2026-02-08"))));
        // A month that starts on Monday, and the first one that can be stored.
        assert_eq!(weeks(day("2026-06-30"))[0], Some(day("2026-06-01")));
        assert_eq!(weeks(day("0001-01-01"))[0], Some(day("0001-01-01")));
    }

    #[test]
    fn keys_move_the_day_and_stay_in_range() {
        let mut calendar = Calendar::new(Some(day("2026-01-31")));
        for (key, expected) in [("pagedown", "2026-02-28"), ("right", "2026-03-01"), ("up", "2026-02-22")] {
            calendar.key(key);
            assert_eq!(calendar.day, day(expected), "{key}");
        }
        let mut last = Calendar::new(Some(day("9999-12-31")));
        last.key("right");
        assert_eq!(last.day, day("9999-12-31"));
    }
}
