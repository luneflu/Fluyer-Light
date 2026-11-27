// view: the retained node every component implements. Root, list, row, button
// and text all speak `View`, so any widget can compose any other.

use crate::gfx::{Canvas, Rect};

/// Frame timing. Today it only carries `now`; stays empty so animation can
/// slot in later without touching the trait surface.
#[derive(Clone, Copy, Default)]
pub struct Ctx {
    pub now: u128,
}

/// Where a click landed. An opaque token: the app maps an id to its own
/// `Action`. Keeps pxui free of any application state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hit(pub u64);

/// Base trait for every component. `render` takes `&mut self` so a node may
/// hold transient UI state (a button's pressed look) with no exterior wiring.
pub trait View {
    fn render(&mut self, cv: &mut Canvas, ctx: &Ctx, area: Rect);

    /// Topmost node claiming a design-space point. Default: not reactive.
    fn hit(&self, _at: (i32, i32), _area: Rect) -> Option<Hit> {
        None
    }

    /// Preferred size for a given max width (used by ListView layout).
    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (0, 0)
    }

    /// Recolour the node's ink, if it has any. Containers use this to tint a
    /// row by its state without knowing the concrete child type.
    fn set_fg(&mut self, _fg: crate::gfx::Color) {}

    /// Available width in design px. Nodes that draw text ellipsise to fit;
    /// containers call this before rendering a child.
    fn set_max_width(&mut self, _w: i32) {}

    /// Animation hook. Return true when a redraw is needed.
    fn tick(&mut self, _dt: f32) -> bool {
        false
    }
}
