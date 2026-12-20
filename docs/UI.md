# UI: canvas, theme, widgets

## Canvas (`pxui/src/gfx.rs`)
```rust
RGB 0x00RRGGBB, Color = u32; rgb(r,g,b), grey(v)
Rect::new(x,y,w,h) / contains(x,y) / union(o)
Canvas::new(&mut [u32], w, h) / with_stride(px, w, h, stride)   // unsafe, padded rows
c.w(), c.h(), c.clear(color), c.clear_dither(top, bot, scale), c.fill(rect, color)
c.blit_masked(src, sw, sh, (x,y), scale)         // 0xAARRGGBB, 0 = skip, integer scale
c.blit_masked_tint(src, sw, sh, (x,y), scale, fg)  // mask blit in one colour
c.blit_9_ramped(src, sw, sh, cap, (x,y), w, h, scale, table)  // 3x3 slice, band repeat
c.set_clip(rect), c.clip()                       // drawing + marks clipped
c.mark(rect), c.mark_all(), c.take_dirty()
magnify_rect(dst, dw, dh, src, sw, sh, scale, dirty)  // presenter upscale
```
`blit_9_ramped`: corners/edges (`cap` source px, scaled) stay 1:1; the middle band repeats — never stretch (stretching smears bevels, repeating a flat row seams).
`ramp(stops, colors) -> [Color; 256]` is a `const fn`: greyscale art keeps its shading but takes the palette. `grey_level(px)` is the index.

## Theme (`pxui/src/theme.rs`) — the whole look, only place with colours/sizes
```
PALETTE   BG rgb(F5D6B3)  FG = BG  BAR_BG = BG  ACCENT rgb(E89F27)
          LIST_TEXT rgb(B48048)  INPUT_PLACEHOLDER rgb(8F4B21)
          INPUT_TEXT rgb(271105)  INPUT_BORDER_FOCUS = INPUT_CURSOR rgb(6C320F)
RAMPS     grey -> colour, dark -> light, stops [0,40,110,180,255]
          LIST_RAMP    B48048 B48048 DBB083 E8C196 F7D0A7   flat rows
          ACTIVE_RAMP  6C320F 6C320F 8F4B21 9D562A C17748   raised: buttons + active row
          PLAYING_RAMP 271105 271105 41200E 502813 5F3119   now-playing + seek trough
SCALE     SCALE 4 (presenter zoom)  TEXT_SCALE 1  ART_SCALE 1  BORDER_W 1
BOX       BOX_PX 16  BOX_CAP 5
BAR       BAR_PADDING 4  BAR_GAP 4  SEEK_HEIGHT 6  SEEK_INSET 1
          TRANSPORT_SIZE BOX_PX  BAR_HEIGHT PAD+SEEK+GAP+TRANSPORT+PAD
LIST      LIST_PADDING_X 4  LIST_PADDING_Y 4  LIST_ROW_GAP 4  (phones: LIST_PADDING_Y_NARROW 2)
INPUT     INPUT_HEIGHT 24  INPUT_MARGIN 4  INPUT_PADDING 4
          INPUT_CURSOR_W 1  INPUT_CURSOR_INSET 3  INPUT_BLINK 0.35 s
BUTTON    BUTTON_PAD 2
```
No widget hardcodes a colour or a length: every one of them reads a token above.
Reskin a surface by editing that ramp's colour list — the sprites are greyscale, so
`flat.png`/`raised.png` inherit any palette. `flat.png` has no black, so its `0` stop
is unused (repeat the darkest colour). Text and icons are flat tints (`Text::fg`,
`Image::fg`), never ramped.

## Widgets (`pxui/src/widgets/`, one file each)
- `view.rs` — `View` trait, `Ctx` (animation hook), `Hit`.
- `text.rs Text { text, scale, fg, wood, max_w }` — direct-data; owns its `String`; `max_w` (set by containers via `View::set_max_width`) ellipsises to `font::fit_text` into a cached `shown` string, so only a relabel/resize re-measures. Solid ink or bevel-wood sprite.
- `input.rs Input { id, text, placeholder, focused }` — single-line search field: `LIST_RAMP` well filling its assigned area (outer `INPUT_MARGIN` owned by parent layout), placeholder `INPUT_PLACEHOLDER`, typed ink `INPUT_TEXT`, focus ring + block cursor in `INPUT_BORDER_FOCUS`, solid on the first focused frame then blinking 0.35 s (no start delay). `hit` = whole slot; the app owns key mapping and filtering.
- `image.rs Image { sprite: Sprite { px, w, h }, fg, scale }` — draws a baked mask sprite in one flat colour (`blit_masked_tint`), centred in its area; `Sprite` is `Copy` so icons share baked art.
- `button.rs Button { id, icon: Option<Image>, chrome, pad, down }` — clickable node; `hit` returns `Hit(id)`; raised plate at rest, flat plate while `down`; icon inset by `pad`; `measure` = `TRANSPORT_SIZE`.
- `list.rs ListView { count, id_base, scroll: i32 px, selected, playing, pad_x, pad_y, gap }` — virtualized: no retained row widgets; `render_with(cv, area, |i| &str)` clips to `area` and paints only visible rows (`first..count` breaking at `area.y + area.h`), reading labels on demand; `row_y = area.y + pad_y + i*stride - scroll`; `hit` checks `area.contains`, adds `scroll` back, and applies `pad_x`.
- `art.rs` — `BOX_CAP` / `ART_SCALE` from theme; `draw_flat(c, rect, ramp)` = rows, now-playing plate, seek trough; `draw_raised(c, rect, ramp)` = buttons, active row; both 9-slice `assets/box/*.png`. `art::icons::{FOLDER,PREV,PLAY,PAUSE,NEXT}` re-export the baked 8×8 `assets/icons/*.png` masks as `Sprite`, so the binary never names a generated module or an icon size; narrow screens shrink the plate (`TRANSPORT_SIZE_NARROW = 12`) rather than the art.
- `seek.rs SeekBar { rect, pos, len, id }` — retained node; app sets `pos`/`len`; `PLAYING_RAMP` flat plate, `ACCENT` fill on `inner()` (rect inset by `SEEK_INSET`, clamped for thin bars). `progress_px` and `frac_at` both use `inner()`, so drawn fill and click agree.

## Layout (`pxui/src/layout.rs`) — single-axis flex, no stored rects
```rust
Track::Fixed(px) | Track::Flex(weight)
layout::row(area, &tracks, gap, pad, &mut out)      // fills out[i] per child
layout::column(area, &tracks, gap, pad, &mut out)
```
`avail = main - 2*pad - gap*(n-1)`; `remain = avail - Σfixed`; `Flex(w)` gets `remain*w/Σweight`, the last flex child absorbs the integer remainder (no 1 px seams). `remain <= 0` → flex gets 0 (fixed wins). Cross axis = area `- 2*pad`, so `pad` insets both axes: a padded `row` of buttons is shorter than its area, pass pad 0 when the parent already insets.

## Composition (app side, `src/ui/`)
- `app.rs` maps `Changed::Progress` to `Outcome::Progress` -> `draw_progress`, so a playing tick repaints only the seek strip (canvas dirty rect drives the presenter magnify).
- `Model::set_query(&str)` refilters into `Model::view` (track indices); `ListView` is virtualized (`ui.list.count = model.len()`), so filter changes rebuild zero row widgets. `player.current` stays a track index, so playback survives a query change.
- `Model::set_viewport(list_h, stride)` + `Action::Scroll(px)`: wheel moves the list by pixels, `Action::Move` still snaps per row via `reveal`. `view::list_metrics(ui, area)` feeds the viewport.
- Now-playing plate is always drawn (idle shows `NOW_PLAYING_IDLE`); narrow screens also use the smaller `TRANSPORT_SIZE_NARROW` plates for the folder and transport buttons, and the bottom bar stacks the title on its own row above the buttons (`BAR_HEIGHT_STACKED`), and on wide windows it shares the button row. Clicking it (`ID_NOW_PLAYING`) toggles the lyric page (hiding folder/search/list while keeping the bottom bar): left (40%) shows square pixelated cover art (`Canvas::blit_scaled`) framed in a `PLAYING_RAMP` flat plate drawn at `COVER_SIZE_NUM/COVER_SIZE_DEN` of the pane and centered in it (or the full square top-left-pinned when the pane is not taller than it is wide — landscape phones), right (60%) shows wrapped synced `.lrc` lyrics with the active line centered, or scrollable plain lyrics; lyric stride runs on cap height: wrapped lines inside one lyric get `LYRIC_WRAP_GAP` (6 px desktop) or `LYRIC_WRAP_GAP_TIGHT` (2 px phones), and separate lyric blocks add `LYRIC_LINE_GAP_WIDE` (6 px) on top. Narrow screens (< `font::NARROW_MAX_W` design px, below tablet) stack instead (a phone-sized macOS window counts, the pick is `font::is_narrow()`, layout breakpoint `font::NARROW_MAX_W`; glyph density uses the wider `font::TEXT_MAX_W`): full-width square cover art top-aligned on top, lyrics directly below it with the active line pinned to the top of the pane (no centering), transport bar still pinned. Missing synced lyrics auto-fetch from `lrclib.net` via `naett` (OS-native HTTP) on a background thread and cache to `<data_dir>/fluyer-light/lyrics/<hash>.lrc`; missing cover art auto-fetches smallest `artworkUrl100` (`100×100`) from iTunes Search API and caches to `<data_dir>/fluyer-light/covers/<hash>.img`. `Escape` or clicking Now Playing again returns to the list.
- Holding Up/Down repeats (shell forwards winit auto-repeat only for those two), so keyboard nav scrolls fast without the wheel.
- `view.rs` owns the retained `Ui` tree and declares the flex tree in four consts: `SCREEN` (top bar `Fixed(INPUT_HEIGHT)` + list `Flex(1)` + bar `Fixed(BAR_HEIGHT)`), `TOP` (folder button `Fixed(TRANSPORT_SIZE)` + search `Flex(1)`, gap/pad `INPUT_MARGIN`), `BAR` (seek + transport row), `TRANSPORT` (name `Flex(1)` + three square buttons). `areas(area) -> Rects { folder, input, list, bar, seek, name, buttons }` is the only place rects exist, and `hit`/`render`/`seek_frac` all call it — no rect maths in the binary, no stored rects.
- Centered status text in `r.list`: `"Loading..."` while background scan runs; `"No tracks"` / `"No matching tracks"` when `view` is empty.
- `build(&labels)` once; `visible_rows(&Ui, area)` derives the list capacity; `render(&mut Ui, &Model, area, &mut Canvas, &Ctx)` projects model state each frame (`playing`/`selected` rows raised; track name on a flat plate inset by `BAR_GAP`); `render_progress` repaints only the seek strip.
- `app.rs` keeps just the window box (`w`, `h`, `inset`) and builds `area = Rect::new(0, inset, w, h - inset)` on demand.
- Developer snapshots (unscaled 1:1 design px -> `~/Pictures/Pixel Studio/Fluyer Light/` or `~/Pictures`): `Cmd/Ctrl+S` exports `.png`, `Cmd/Ctrl+Shift+S` exports layered `.psp` (v2, each UI component on its own layer).

## Traps
- `Rect::contains` is inclusive-exclusive; hit-testing and drawing must use the same rect source or clicks drift.
- List hit-testing must apply `pad_x` via `inner_x()`; ignoring it makes rows clickable in the margin.
- Flex `pad` insets the cross axis too: a `row` with pad shrinks child heights. Pass 0 when the parent already insets (the transport row relies on the bar's padding).
- Widgets draw at 1 art px = 1 design px. `theme::SCALE` is only the presenter's whole-frame upscale; a component never multiplies it itself.
