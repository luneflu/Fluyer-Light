// layout: single-axis flex. Declare tracks; child rects are computed, never
// stored. Zero allocation: results fill a caller slice.
//
//   row(area, &[Track::Flex(1), Track::Fixed(48)], gap, pad, &mut out)

use crate::gfx::Rect;

/// How a child claims space along the main axis.
#[derive(Clone, Copy)]
pub enum Track {
    /// Exactly this many design px.
    Fixed(i32),
    /// A share of what is left after the fixed tracks and gaps. 0 weight = 0 px.
    Flex(u32),
}

fn flex(area: Rect, tracks: &[Track], gap: i32, pad: i32, vertical: bool, out: &mut [Rect]) {
    assert_eq!(out.len(), tracks.len(), "layout: out must match tracks");
    let n = tracks.len() as i32;
    let main = if vertical { area.h } else { area.w };
    let cross = if vertical { area.w } else { area.h };

    let avail = (main - 2 * pad - gap * (n - 1).max(0)).max(0);
    let mut fixed = 0;
    let mut weight = 0u32;
    for t in tracks {
        match *t {
            Track::Fixed(v) => fixed += v,
            Track::Flex(w) => weight += w,
        }
    }
    let remain = (avail - fixed).max(0);

    let mut pen = if vertical { area.y } else { area.x } + pad;
    let mut given = 0;
    for (i, t) in tracks.iter().enumerate() {
        let len = match *t {
            Track::Fixed(v) => v,
            Track::Flex(w) => {
                let share = if weight == 0 { 0 } else { remain * w as i32 / weight as i32 };
                // Last flex child absorbs the integer remainder: no 1 px seams.
                let last = !tracks[i + 1..].iter().any(|t| matches!(t, Track::Flex(_)));
                let len = if last && weight > 0 { remain - given } else { share };
                given += share;
                len
            }
        }
        .max(0);
        out[i] = if vertical {
            Rect::new(area.x + pad, pen, (cross - 2 * pad).max(0), len)
        } else {
            Rect::new(pen, area.y + pad, len, (cross - 2 * pad).max(0))
        };
        pen += len + gap;
    }
}

/// Left-to-right children. Height = area height minus padding.
pub fn row(area: Rect, tracks: &[Track], gap: i32, pad: i32, out: &mut [Rect]) {
    flex(area, tracks, gap, pad, false, out);
}

/// Top-to-bottom children. Width = area width minus padding.
pub fn column(area: Rect, tracks: &[Track], gap: i32, pad: i32, out: &mut [Rect]) {
    flex(area, tracks, gap, pad, true, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_and_flex_split() {
        let mut out = [Rect::default(); 3];
        row(
            Rect::new(0, 0, 800, 48),
            &[Track::Flex(1), Track::Fixed(48), Track::Fixed(48)],
            8,
            0,
            &mut out,
        );
        assert_eq!(out[0], Rect::new(0, 0, 688, 48));
        assert_eq!(out[1], Rect::new(696, 0, 48, 48));
        assert_eq!(out[2], Rect::new(752, 0, 48, 48));
    }

    #[test]
    fn flex_absorbs_remainder() {
        let mut out = [Rect::default(); 3];
        row(
            Rect::new(0, 0, 101, 10),
            &[Track::Flex(1), Track::Flex(1), Track::Flex(1)],
            0,
            0,
            &mut out,
        );
        // 101 / 3 = 33 each, last takes 35: no missing pixel column.
        assert_eq!(out.iter().map(|r| r.w).sum::<i32>(), 101);
        assert_eq!(out[2].w, 35);
    }

    #[test]
    fn fixed_wins_when_space_runs_out() {
        let mut out = [Rect::default(); 2];
        row(
            Rect::new(0, 0, 40, 10),
            &[Track::Fixed(100), Track::Flex(1)],
            0,
            0,
            &mut out,
        );
        assert_eq!(out[0].w, 100);
        assert_eq!(out[1].w, 0);
    }
}
