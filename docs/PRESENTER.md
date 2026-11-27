# Presenters (`crates/pxui/src/platform/`)

`platform/mod.rs` cfg-selects one backend; only this module knows winit.

```rust
Presenter::attach(&Rc<Window>, PhysicalSize<u32>) -> Option<Self>
presenter.size() -> (i32, i32)                        // design px
presenter.resize(&Window, PhysicalSize<u32>)          // mapping inside the backend
presenter.cursor(PhysicalPosition<f64>) -> (i32, i32) // design px, for hit-testing
presenter.draw(|&mut Canvas|)
presenter.partial_ok() -> bool                   // false on softbuffer: no partial repaint
platform::reexec_nano_off()
```

## macOS (`macos.rs` + `present.m`)
- One `BGRA` IOSurface (int `0x42475241`) at design px as the NSView layer `contents`; compositor nearest-upscales by `theme::SCALE`. Buffer = `w*h*4`, not backing store `w*h*16`.
- `contentsScale 1.0`, `kCAGravityTopLeft`, nearest min/mag, `setContentsChanged` inside a disabled-actions transaction.
- Canvas in points: `Canvas::with_stride(px, w, h, flp_stride())`.
- Built by `crates/pxui/build.rs` with `clang -O2 -fobjc-arc`; links `Cocoa, QuartzCore, IOSurface` + `objc` as a lib (framework `objc` does not exist).

## Windows/Linux (`softbuffer_presenter.rs`)
- Buffers are physical-px sized (softbuffer blits 1:1), so the presenter renders design px into the buffer top-left and `gfx::magnify_inplace`s the frame by `theme::SCALE`: backwards writes, one buffer, no scratch. Consequence: `partial_ok() == false` — the magnify consumes the design frame, so every present must redraw and rescale everything (a partial pass would rescale already-scaled pixels). RAM = physical surface only; CPU is a full-frame pass per repaint.

## Traps
- Resizing on macOS must allocate a new IOSurface and a fresh CALayer; assigning `layer.contents` in place stops CoreAnimation repainting.
- `theme::SCALE` is applied exactly once, in the presenter: `size()`/`cursor()` return design px (physical or points divided by SCALE). Scaling again in a widget or the app lands clicks at double coords.
- macOS: the design-px IOSurface is SCALE times smaller than the view; the compositor upscales it, so `design()` divides points by SCALE. It also keeps the design frame, so `partial_ok()` is true. softbuffer magnifies in place and cannot do partial repaints.
- `CALayer -setContentsChanged` is SPI: needs a category declaration to compile.
- softbuffer's buffer is not persistent (freshly zeroed on macOS), so never rely on previous contents for partial repaints.
