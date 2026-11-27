// input: a single-line text field. Flat well (LIST_RAMP) with a placeholder,
// focus ring and a block cursor. The plate is inset inside its slot so the
// field never touches the list. Owns its text; the app maps keys.

use crate::gfx::{Canvas, Color, Rect};
use crate::theme::{
    INPUT_BORDER_FOCUS, INPUT_CURSOR, INPUT_MARGIN, INPUT_PADDING, INPUT_PLACEHOLDER, INPUT_TEXT,
    LIST_RAMP,
};
use crate::view::{Ctx, Hit, View};
use crate::{font, widgets::art};

#[derive(Clone)]
pub struct Input {
    pub id: u64,
    pub text: String,
    pub placeholder: String,
    pub focused: bool,
}

impl Input {
    pub fn new(id: u64, placeholder: impl Into<String>) -> Self {
        Self {
            id,
            text: String::new(),
            placeholder: placeholder.into(),
            focused: false,
        }
    }

    pub fn push(&mut self, c: char) {
        self.text.push(c);
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }

    pub fn set_focused(&mut self, on: bool) {
        self.focused = on;
    }

    /// The well: the slot minus `INPUT_MARGIN`, so there is a gap all round.
    fn well(area: Rect) -> Rect {
        let m = INPUT_MARGIN.min(area.w / 2).min(area.h / 2).max(0);
        Rect::new(area.x + m, area.y + m, (area.w - 2 * m).max(0), (area.h - 2 * m).max(0))
    }
}

impl View for Input {
    fn render(&mut self, cv: &mut Canvas, _ctx: &Ctx, area: Rect) {
        let well = Self::well(area);
        art::draw_flat(cv, well, &LIST_RAMP);
        if self.focused {
            // Crisp 1 px ring: the ramp border stop is too soft for focus.
            let (x, y, w, h) = (well.x, well.y, well.w, well.h);
            cv.fill(Rect::new(x, y, w, 1), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x, y + h - 1, w, 1), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x, y, 1, h), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x + w - 1, y, 1, h), INPUT_BORDER_FOCUS);
        }
        let shown = if self.text.is_empty() { &self.placeholder } else { &self.text };
        let fg: Color = if self.text.is_empty() { INPUT_PLACEHOLDER } else { INPUT_TEXT };
        let ink = font::ink_bounds(shown, 1);
        let tx = well.x + INPUT_PADDING;
        let ty = well.y + (well.h - ink.h) / 2 - ink.y;
        font::draw(cv, shown, tx, ty, 1, fg);
        if self.focused {
            // Always-on block cursor: no blink, no animation cost.
            let cx = tx + font::text_width(&self.text, 1);
            cv.fill(Rect::new(cx, well.y + 3, 1, (well.h - 6).max(1)), INPUT_CURSOR);
        }
    }

    fn hit(&self, at: (i32, i32), area: Rect) -> Option<Hit> {
        (area.w > 0
            && at.0 >= area.x
            && at.1 >= area.y
            && at.0 < area.x + area.w
            && at.1 < area.y + area.h)
            .then_some(Hit(self.id))
    }

    fn measure(&self, _max_w: i32) -> (i32, i32) {
        (0, crate::theme::INPUT_HEIGHT)
    }
}
