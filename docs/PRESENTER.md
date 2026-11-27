# Presenters (`crates/pxui/src/platform/`)

`platform/mod.rs` cfg-selects one backend; only this module knows winit.

```rust
Presenter::PERSISTENT -> bool                             // true if back buffer keeps prior frame
Presenter::attach(&Rc<Window>, PhysicalSize<u32>) -> Option<Self>
presenter.size() -> (i32, i32)                        // design px
presenter.resize(&Window, PhysicalSize<u32>)          // mapping inside the backend
presenter.cursor(PhysicalPosition<f64>) -> (i32, i32) // design px, for hit-testing
presenter.px_to_design(f64) -> f64                    // fractional design px (scroll)
presenter.draw(|&mut Canvas|)
platform::reexec_nano_off()
```

## macOS (`macos.rs` + `present.m`)
- One `BGRA` IOSurface (int `0x42475241`) at design px as the NSView layer `contents`; compositor nearest-upscales by `theme::SCALE`. Buffer = `w*h*4`, not backing store `w*h*16`.
- `contentsScale 1.0`, `kCAGravityResize`, nearest min/mag, `setContentsChanged` inside a disabled-actions transaction.
- Persistent design-px `scratch: Vec<u32>` so `draw_progress` paints only the seek strip before copying to the locked IOSurface (`PERSISTENT = true`).
- Built by `crates/pxui/build.rs` with `clang -O2 -fobjc-arc`; links `Cocoa, QuartzCore, IOSurface` + `objc` as a lib (framework `objc` does not exist).

## Windows/Linux (`softbuffer_presenter.rs`)
- Buffers are physical-px sized (softbuffer blits 1:1), so the presenter renders into a persistent design-px `scratch: Vec<u32>` and `gfx::magnify_rect`s only the canvas dirty rect by `theme::SCALE`. A progress tick therefore repaints one strip, not the frame; scratch resizes with the surface, never per frame.

## Traps
- Resizing on macOS keeps the single `CALayer` sublayer (`[v.layer addSublayer:g_layer]`, `kCALayerWidthSizable | kCALayerHeightSizable`) and swaps only the backing `IOSurface`s; never assign `v.layer` directly because `fullsize_content_view` makes `v` layer-backed so AppKit overwrites `v.layer.contents` with gray on resize.
- `theme::SCALE` is applied exactly once, in the presenter: `size()`/`cursor()` return design px (physical or points divided by SCALE). Scaling again in a widget or the app lands clicks at double coords.
- macOS: the design-px IOSurface is SCALE times smaller than the view; the compositor upscales it, so `design()` divides points by SCALE. softbuffer needs the explicit magnify loop.
- `CALayer -setContentsChanged` is SPI: needs a category declaration to compile.
- softbuffer's buffer is not persistent (freshly zeroed on macOS), so never rely on previous contents for partial repaints.
