//! The shared dropdown's open list, floating over whatever lies beneath its field rather than
//! taking room in the layout (#1530, superseding the inline placement of #192): beneath the field,
//! or above it when the window has no room below, the same width as the field and flush against
//! it. The list drops its border on the field's side, so the field's own accent edge is the seam
//! and the two read as one control, and its shadow falls away from the field.
//!
//! The field records where it was laid out in an [`Anchor`] as it prepaints, and the
//! [`FloatingList`] reads it as it prepaints after the field in the same frame, so the list needs no
//! state between frames and can sit anywhere in the tree after its field: in a `gpui::deferred`
//! beside the field, which paints it over everything, or as the last child of a layer already
//! deferred (the Transactions filter popover), since `gpui` refuses a deferred draw inside another.
//!
//! Behind the list sits a window-sized backdrop that takes every mouse-down outside the list,
//! closing it as `esc` would and keeping the press from reaching anything beneath: a click outside
//! an open list never presses a button or picks a row. It takes the scroll wheel and hover too, on
//! purpose: what lies beneath can't scroll away from a list floating at its field.
//!
//! A page's list never floats over the Shell's overlays (the palette, the file explorer, a hosted
//! Dialog): while one covers the page, [`ShellOverlay`], the page draws its select with no list,
//! [`PageRender`], the list staying open in its Presenter for when the overlay closes. A Dialog's
//! own select is drawn outside any page and floats over its Dialog as usual.

use std::{cell::Cell, rc::Rc};

use gpui::Global;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, Pixels, Position, SharedString, Size,
    Style, Window, div, point, prelude::*, px,
};

use crate::{dialog, theme::color};

/// Where the field was laid out this frame, written as it prepaints.
#[derive(Clone, Default)]
pub struct Anchor(Rc<Cell<Option<Bounds<Pixels>>>>);

impl Anchor {
    /// An invisible child filling its parent, which must be positioned and have no padding or
    /// border, that records the parent's bounds: the field's, when the field is its only other
    /// child. It goes first, so it starts at the parent's top-left corner: insets don't move it,
    /// and after the field it would sit below it.
    pub fn recorder(&self) -> impl IntoElement {
        let anchor = self.0.clone();
        gpui::canvas(
            move |bounds, _, _| anchor.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

/// Whether one of the Shell's overlays covers the page this frame: set by `Root` as it draws.
#[derive(Clone, Copy, Default)]
pub struct ShellOverlay(pub bool);

impl Global for ShellOverlay {}

/// Whether a covered page is drawing now: set by [`CoveredPage`] around its page's layout, so a
/// select drawn then draws no list.
#[derive(Clone, Copy, Default)]
pub struct PageRender {
    pub covered: bool,
}

impl Global for PageRender {}

/// A page an overlay covers, as `ModulePage` draws it: [`PageRender`] is set while the page lays
/// out, which is when a `form::select_field::SelectField` on it draws, after the page's own
/// render has returned.
pub struct CoveredPage(AnyElement);

impl CoveredPage {
    pub fn new(page: AnyElement) -> Self {
        Self(page)
    }
}

impl IntoElement for CoveredPage {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for CoveredPage {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    /// The page's own layout, so wrapping it changes nothing of where it goes.
    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        cx.set_global(PageRender { covered: true });
        let layout = self.0.request_layout(window, cx);
        cx.set_global(PageRender::default());
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.0.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
}

/// Whether a select drawn now leaves its open list out: it is on a page an overlay covers.
pub fn lists_hidden(cx: &App) -> bool {
    cx.try_global::<PageRender>()
        .is_some_and(|page| page.covered)
}

/// Which side of its field an open list opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
}

/// Builds the open list for the side it opens on, which drops its border on the field's side: the
/// side is known only once the list has been measured, and a laid-out element can't be restyled.
pub type ListBuilder = Box<dyn Fn(Side, &mut App) -> AnyElement>;

/// Where an open list of `size` goes beside a `field` in a window `viewport`, and the side it
/// takes: flush below the field, or flush above it when below would run past the window's bottom
/// and above wouldn't run past its top. When neither side has room it takes the roomier side,
/// pulled back inside the window, and it never runs past the window's right edge.
pub fn placement(
    field: Bounds<Pixels>,
    size: Size<Pixels>,
    viewport: Size<Pixels>,
) -> (gpui::Point<Pixels>, Side) {
    let below = field.bottom();
    let above = field.origin.y - size.height;
    let fits_below = below + size.height <= viewport.height;
    let fits_above = above >= px(0.0);
    let (y, side) = if fits_below {
        (below, Side::Below)
    } else if fits_above {
        (above, Side::Above)
    } else {
        let room_below = viewport.height - below;
        let room_above = field.origin.y;
        let (y, side) = if room_below >= room_above {
            (below, Side::Below)
        } else {
            (above, Side::Above)
        };
        (y.min(viewport.height - size.height).max(px(0.0)), side)
    };
    let x = field.origin.x.min(viewport.width - size.width).max(px(0.0));
    (point(x, y), side)
}

/// The open list, built by `list` for the side it opens on, floating at its field's [`Anchor`]
/// over a backdrop that sends `on_dismiss` for a mouse-down outside it.
pub struct FloatingList {
    id: SharedString,
    anchor: Anchor,
    list: Option<ListBuilder>,
    on_dismiss: dialog::OnClick,
}

impl FloatingList {
    pub fn new(
        id: SharedString,
        anchor: Anchor,
        list: ListBuilder,
        on_dismiss: dialog::OnClick,
    ) -> Self {
        Self {
            id,
            anchor,
            list: Some(list),
            on_dismiss,
        }
    }
}

/// The list `build` draws for `side`, occluding so a press on the list is the list's alone, never
/// the backdrop's behind it, laid out `width` wide; with the size it took.
fn laid_out(
    build: &ListBuilder,
    side: Side,
    width: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, Size<Pixels>) {
    let offset = match side {
        Side::Below => px(4.0),
        Side::Above => px(-4.0),
    };
    let list = build(side, cx);
    let mut list = div()
        .occlude()
        .w(width)
        .bg(color::background(cx))
        .shadow(vec![BoxShadow {
            color: color::dialog_shadow(cx).into(),
            offset: point(px(0.0), offset),
            blur_radius: px(12.0),
            spread_radius: px(0.0),
        }])
        .child(list)
        .into_any_element();
    let size = list.layout_as_root(
        Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::MinContent,
        },
        window,
        cx,
    );
    (list, size)
}

/// A window-sized layer `viewport` big that takes every mouse-down, sending `on_dismiss` and
/// keeping the press from anything beneath: what closes an open menu or list on a click outside
/// it. It sends once: a second press reaching it before the next frame (a quick double-click) is
/// swallowed, never sent again to what has already closed.
pub fn dismiss_backdrop(
    selector: String,
    viewport: Size<Pixels>,
    on_dismiss: dialog::OnClick,
) -> gpui::Stateful<gpui::Div> {
    let sent = Cell::new(false);
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .w(viewport.width)
        .h(viewport.height)
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            if !sent.replace(true) {
                on_dismiss(window, cx);
            }
        })
}

/// The backdrop and the list, laid out and placed, ready to paint.
pub struct Placed {
    backdrop: AnyElement,
    list: AnyElement,
}

impl IntoElement for FloatingList {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for FloatingList {
    type RequestLayoutState = ();
    type PrepaintState = Option<Placed>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    /// Takes no room: the list is laid out on its own as it prepaints, once its field's width is
    /// known.
    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let field = self.anchor.0.get()?;
        let build = self.list.take()?;
        let viewport = window.viewport_size();

        let mut backdrop = dismiss_backdrop(
            format!("{}-dismiss", self.id),
            viewport,
            self.on_dismiss.clone(),
        )
        .into_any_element();
        backdrop.prepaint_as_root(
            point(px(0.0), px(0.0)),
            viewport.map(AvailableSpace::Definite),
            window,
            cx,
        );

        // Whichever horizontal border it drops, the list is the same height, so the list drawn
        // for below measures either.
        let (mut list, size) = laid_out(&build, Side::Below, field.size.width, window, cx);
        let (at, side) = placement(field, size, viewport);
        if side == Side::Above {
            list = laid_out(&build, Side::Above, field.size.width, window, cx).0;
        }
        list.prepaint_at(at, window, cx);

        Some(Placed { backdrop, list })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        placed: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(placed) = placed {
            placed.backdrop.paint(window, cx);
            placed.list.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    const WINDOW: Size<Pixels> = Size {
        width: px(1000.0),
        height: px(800.0),
    };

    fn field(left: f32, top: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(left), px(top)), size(px(200.0), px(36.0)))
    }

    fn list(height: f32) -> Size<Pixels> {
        size(px(200.0), px(height))
    }

    #[test]
    fn a_list_with_room_below_opens_flush_below_its_field() {
        assert_eq!(
            placement(field(40.0, 100.0), list(200.0), WINDOW),
            (point(px(40.0), px(136.0)), Side::Below)
        );
    }

    #[test]
    fn a_list_with_no_room_below_opens_flush_above_its_field() {
        assert_eq!(
            placement(field(40.0, 700.0), list(200.0), WINDOW),
            (point(px(40.0), px(500.0)), Side::Above)
        );
    }

    #[test]
    fn a_list_with_room_on_neither_side_takes_the_roomier_one_inside_the_window() {
        assert_eq!(
            placement(field(40.0, 300.0), list(600.0), WINDOW),
            (point(px(40.0), px(200.0)), Side::Below),
            "below has more room, pulled up to end at the window's bottom"
        );
        assert_eq!(
            placement(field(40.0, 500.0), list(600.0), WINDOW),
            (point(px(40.0), px(0.0)), Side::Above),
            "above has more room, pulled down to start at the window's top"
        );
    }

    #[test]
    fn a_list_never_runs_past_the_windows_right_edge() {
        assert_eq!(
            placement(field(900.0, 100.0), list(200.0), WINDOW),
            (point(px(800.0), px(136.0)), Side::Below)
        );
    }
}
