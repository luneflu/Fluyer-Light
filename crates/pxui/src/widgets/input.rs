// input: a single-line text field. Flat well (LIST_RAMP) with a placeholder,
// focus ring and a block cursor. The plate is inset inside its slot so the
// field never touches the list. Owns its text; the app maps keys.

use crate::gfx::{Canvas, Color, Rect};
use crate::theme::{
    BORDER_W, INPUT_BORDER_FOCUS, INPUT_CURSOR, INPUT_CURSOR_INSET, INPUT_CURSOR_W, INPUT_MARGIN,
    INPUT_PADDING, INPUT_PLACEHOLDER, INPUT_TEXT, LIST_RAMP, TEXT_SCALE,
};
use crate::view::{Ctx, Hit, View};
use crate::{font, widgets::art};

#[derive(Clone)]
pub struct Input {
    pub id: u64,
    pub text: String,
    pub placeholder: String,
    pub focused: bool,
    /// Seconds since the cursor toggled; 0.0 = solid, so focusing shows it
    /// immediately and the blink starts from there.
    blink: f32,
    cursor_on: bool,
}

impl Input {
    pub fn new(id: u64, placeholder: impl Into<String>) -> Self {
        Self {
            id,
            text: String::new(),
            placeholder: placeholder.into(),
            focused: false,
            blink: 0.0,
            cursor_on: true,
        }
    }

    pub fn push(&mut self, c: char) {
        self.text.push(c);
        self.blink = 0.0;
        self.cursor_on = true;
    }

    pub fn backspace(&mut self) {
        self.text.pop();
        self.blink = 0.0;
        self.cursor_on = true;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.blink = 0.0;
        self.cursor_on = true;
    }

    pub fn set_focused(&mut self, on: bool) {
        self.focused = on;
        // Solid on the first frame of focus: the animation must not look delayed.
        self.blink = 0.0;
        self.cursor_on = true;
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
            cv.fill(Rect::new(x, y, w, BORDER_W), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x, y + h - BORDER_W, w, BORDER_W), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x, y, BORDER_W, h), INPUT_BORDER_FOCUS);
            cv.fill(Rect::new(x + w - BORDER_W, y, BORDER_W, h), INPUT_BORDER_FOCUS);
        }
        let shown = if self.text.is_empty() { &self.placeholder } else { &self.text };
        let fg: Color = if self.text.is_empty() { INPUT_PLACEHOLDER } else { INPUT_TEXT };
        let ink = font::ink_bounds(shown, TEXT_SCALE);
        let tx = well.x + INPUT_PADDING;
        let ty = well.y + (well.h - ink.h) / 2 - ink.y;
        font::draw(cv, shown, tx, ty, TEXT_SCALE, fg);
        if self.focused && self.cursor_on {
            let cx = tx + font::text_width(&self.text, TEXT_SCALE);
            cv.fill(
                Rect::new(
                    cx,
                    well.y + INPUT_CURSOR_INSET,
                    INPUT_CURSOR_W,
                    (well.h - 2 * INPUT_CURSOR_INSET).max(1),
                ),
                INPUT_CURSOR,
            );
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

    /// Cursor blink, 0.35 s per phase. Solid right after focus or a keystroke.
    fn tick(&mut self, dt: f32) -> bool {
        if !self.focused {
            return false;
        }
        self.blink += dt;
        if self.blink < crate::theme::INPUT_BLINK {
            return false;
        }
        self.blink = 0.0;
        self.cursor_on = !self.cursor_on;
        true
    }
}
