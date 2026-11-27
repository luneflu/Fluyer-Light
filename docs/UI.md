# UI: canvas, theme, widgets

## Canvas (`pxui/src/gfx.rs`)
```rust
RGB 0x00RRGGBB, Color = u32; rgb(r,g,b), grey(v)
Rect::new(x,y,w,h) / contains(x,y) / union(o)
Canvas::new(&mut [u32], w, h) / with_stride(px, w, h, stride)   // unsafe, padded rows
c.w(), c.h(), c.clear(color), c.fill(rect, color)
c.blit(src, sw, sh, (x,y))                       // opaque, no scale
c.blit_1bpp(src, sw, sh, (x,y), fg)              // 1bpp mask + flat colour
c.blit_masked(src, sw, sh, (x,y), scale)         // 0xAARRGGBB, 0 = skip, integer scale
c.blit_masked_tint(src, sw, sh, (x,y), scale, fg)  // mask blit in one colour
c.blit_sliced(left, mid, right, tw, th, (x,y), w, scale)  // 3 horizontal tiles
c.blit_9(src, sw, sh, cap, (x,y), w, h, scale)   // 3x3 slice, band repeat
c.blit_9_ramped(..., &BOX_RAMP)                  // same, grey -> palette colour
c.mark(rect), c.mark_all(), c.dirty(), c.take_dirty()
```
`blit_9`: corners/edges (`cap` source px, scaled) stay 1:1; the middle band repeats — never stretch (stretching smears bevels, repeating a flat row seams).
`ramp(stops, colors) -> [Color; 256]` is a `const fn`: greyscale art keeps its shading but takes the palette. `grey_level(px)` is the index.

## Theme (`pxui/src/theme.rs`) — only place with colours/sizes
```
BG grey(0x18)  FG grey(0xF0)  BAR_BG grey(0x1C)  TRACK_BG grey(0x30)
PALETTE  BOX_STOPS [0,40,110,180,255]   BOX_COLORS [shadow,dark,base,light,highlight]
         BOX_RAMP = ramp(BOX_STOPS, BOX_COLORS)    // recolours assets/box art
SCALE 1 (text)  SPRITE 3 (16 px sprites)  BAR_PAD 8  BAR_GAP 8
SEEK_H 8*SCALE  ICON_SCALE 4 (8 px masks)  TRANSPORT_SIZE FLAT_W*SPRITE  BAR_H PAD+SEEK_H+GAP+ICON+PAD
LIST_PAD_X 24  LIST_PAD_Y 0  LIST_GAP 24
```
Reskin the boxes by editing `BOX_COLORS` only — the sprites are greyscale, so one ramp covers flat + raised. Adding a stop means editing `BOX_STOPS` too (same length).

## View tree (`pxui/src/view.rs`)
Every component implements `View`: `render(&mut self, cv, ctx, area)`, `hit(at, area) -> Option<Hit>`, `measure(max_w) -> (w,h)`, and a defaulted `tick(dt) -> bool` for animation. `render` is `&mut self` so nodes keep transient state (a button's pressed look). A `Hit(u64)` is an opaque token; the app maps ids to `core::model::Action`.

## Widgets (`pxui/src/widgets/`, one file each)
- `view.rs` — `View` trait, `Ctx` (animation hook), `Hit`.
- `text.rs Text { text, scale, fg, wood }` — direct-data; owns its `String`, measures via the baked atlas; solid ink or bevel-wood sprite.
- `image.rs Image { sprite: Sprite { px, w, h }, fg, scale }` — draws a baked mask sprite in one flat colour (`blit_masked_tint`), centred in its area; `Sprite` is `Copy` so icons share baked art.
- `button.rs Button { id, icon: Option<Image>, chrome, pad, down }` — clickable node; `hit` returns `Hit(id)`; raised plate at rest, flat plate while `down`; icon inset by `pad`; `measure` = `TRANSPORT_SIZE`.
- `list.rs ListView { children: Vec<Box<dyn View>>, id_base, scroll, selected, playing }` — positions/clips/scrolls child rows, answers a visible row `i` with `Hit(id_base+i)`; every row gets the flat plate, `selected` and `playing` rows get raised on top.
- `art.rs` — `BOX_CAP = 5`, `draw_flat(c, rect)` = row plate + now-playing plate, `draw_raised(c, rect)` = button/active row plate; both 9-slice `assets/box/*.png` through `BOX_RAMP`.
- `seek.rs SeekBar { rect, pos, len, id }` — retained node; app sets `pos`/`len`; `frac_at(x)` routes clicks.

## Composition (app side, `src/ui/`)
- `layout.rs` builds every rect from `(w, h, inset)`; `slot(0..2)` = prev/play/next, `name_room()` = room left of the buttons.
- `view.rs` owns the retained `Ui` tree (list, track `Text`, three transport `Button`s, `SeekBar`): `build(&labels)` once, `hit(&Ui,&Layout,x,y) -> Option<Hit>`, `render(&mut Ui,&Model,&Layout,&mut Canvas)` projects model state into the tree each frame (`playing` row raised; bottom-left track name on a flat plate inset by `BAR_GAP`), `render_progress` repaints only the seek strip.

## Traps
- `Rect::contains` is inclusive-exclusive; hit-testing and drawing must use the same rect source or clicks drift.
- List hit-testing must apply `pad_x` via `inner_x()`; ignoring it makes rows clickable in the margin.
- One art px = `ART` device px, one font px = `SCALE` device px; mismatch shows as text thicker than the sprites.
