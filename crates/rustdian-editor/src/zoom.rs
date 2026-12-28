//! Text drawn larger or smaller than usual, as in the cards of a board. GPUI cannot transform what is painted.

use std::cell::Cell;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Size, Style, Window,
};

thread_local! {
    static ZOOM: Cell<f32> = const { Cell::new(1.) };
}

/// Every size of this crate goes through here, and those of the application that are drawn inside `zoomed`.
pub fn px(value: f32) -> Pixels {
    gpui::px(value * ZOOM.get())
}

/// The opposite of [`px`], for what was measured.
pub(crate) fn unzoomed(value: Pixels) -> f32 {
    f32::from(value) / ZOOM.get()
}

/// Runs something with the sizes of this crate changed.
pub fn with_zoom<T>(zoom: f32, run: impl FnOnce() -> T) -> T {
    struct Restore(f32);
    impl Drop for Restore {
        fn drop(&mut self) {
            ZOOM.set(self.0);
        }
    }
    let _restore = Restore(ZOOM.replace(zoom));
    run()
}

/// What `build` makes with that zoom, in a box of a known size. The theme it uses has to be scaled as much.
pub fn zoomed(zoom: f32, size: Size<Pixels>, build: impl FnOnce() -> AnyElement) -> Zoomed {
    Zoomed { zoom, size, child: with_zoom(zoom, build) }
}

pub struct Zoomed {
    zoom: f32,
    size: Size<Pixels>,
    child: AnyElement,
}

impl IntoElement for Zoomed {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Zoomed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style { flex_shrink: 0., ..Style::default() };
        style.size = self.size.map(|length| length.into());
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        with_zoom(self.zoom, || {
            self.child.layout_as_root(bounds.size.map(AvailableSpace::Definite), window, cx);
            self.child.prepaint_at(bounds.origin, window, cx);
        });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        with_zoom(self.zoom, || self.child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_goes_back_even_when_nested() {
        let sizes = with_zoom(0.5, || (px(10.), with_zoom(2., || px(10.)), px(10.), unzoomed(gpui::px(10.))));
        assert_eq!(sizes, (gpui::px(5.), gpui::px(20.), gpui::px(5.), 20.));
        assert_eq!(px(10.), gpui::px(10.));
    }
}
