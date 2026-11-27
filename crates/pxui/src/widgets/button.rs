// button: a clickable View. A button is a View that answers hits with its own
// id and owns its transient pressed state: raised plate normally, flat plate
// while held. The face is an optional Image centred inside the plate.

use crate::gfx::{Canvas, Rect};
use crate::theme::{ACTIVE_RAMP, PLAYING_RAMP, SPRITE_SCALE, TRANSPORT_SIZE};
use crate::view::{Ctx, Hit, View};
use crate::widgets::art;
use crate::widgets::image::Image;

pub struct Button {
    pub id: u64,
    pub icon: Option<Image>,
    /// Draw the plate behind the icon.
    pub chrome: bool,
    /// Inset of the icon inside the plate, so the bevel stays visible.
    pub pad: i32,
    pub down: bool,
}

impl Button {
    pub fn new(id: u64, icon: Option<Image>) -> Self {
        Self { id, icon, chrome: true, pad: 2 * SPRITE_SCALE, down: false }
    }

    fn inner(&self, area: Rect) -> Rect {
        let p = self.pad.min(area.w / 2).min(area.h / 2).max(0);
        Rect::new(area.x + p, area.y + p, (area.w - 2 * p).max(0), (area.h - 2 * p).max(0))
    }
}

impl View for Button {
    fn render(&mut self, cv: &mut Canvas, ctx: &Ctx, area: Rect) {
        if self.chrome {
            // held = sunk: the raised plate is what a button looks like at rest
            if self.down {
                art::draw_flat(cv, area, &PLAYING_RAMP);
            } else {
                art::draw_raised(cv, area, &ACTIVE_RAMP);
            }
        }
        let inner = self.inner(area);
        if let Some(icon) = &mut self.icon {
            icon.render(cv, ctx, inner);
        }
    }

    fn hit(&self, at: (i32, i32), area: Rect) -> Option<Hit> {
        (area.w > 0
            && area.h > 0
            && at.0 >= area.x
            && at.1 >= area.y
            && at.0 < area.x + area.w
            && at.1 < area.y + area.h)
            .then_some(Hit(self.id))
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (TRANSPORT_SIZE, TRANSPORT_SIZE)
    }
}
