# Architecture

One-way deps. UI is a retained View tree (`pxui/src/view.rs`); core stays stateless FP.

```
main.rs  winit loop, Presenter, event → app
  app.rs  Event → ui::view::hit → core::model::Action → core::model::Changed → present
    core/   model.rs  Model { library, loading, selected, player } + Action + Changed
            player.rs transport over fluyer-audio
            library.rs fs walk + lofty metadata scan (Artist - Title) + rkyv zero-copy cache (`tracks.rkyv`, mtime+size incremental)
    ui/     view.rs   owned Ui tree + flex consts; areas() derives every rect
    fluyer-pxui   gfx, view(::View/Hit), layout(flex), font, theme, widgets, platform::Presenter
    fluyer-audio  flat fns: init/play/toggle/seek/is_playing/progress/quit
+
+  crates/bundle  fluyer-bundle: build-time packaging only (macOS .app), never linked
```

Rules, grep-checkable:
- `core` must not contain `crate::ui` or `winit`.
- `ui` must not contain `crate::platform` or `crate::app`.
- `crates/*` must not contain `crate::core` or `crate::app`.
- List scroll is a pixel offset in `Model::offset`; `Model::reveal` snaps it per row when the cursor moves; only transient UI
  state (button `down`) lives in the tree. Core stays pure.
- Colours and sizes only in `crates/pxui/src/theme.rs`.
- Design px vs device px: canvas is design px everywhere; only the presenter maps points.

## Build / bake
```
cargo build --release --offline
cargo run -p fluyer-pxui --release --example gen_font -- 48      # atlas
cargo run -p fluyer-pxui --release --example gen_icons          # icon masks
cargo run -p fluyer-pxui --release --example gen_boxes          # box plates

# package (after a release build); see docs/BUNDLE.md
cargo run -p fluyer-bundle -- macos            # -> target/Fluyer Light.app
```
Bakers resolve `CARGO_MANIFEST_DIR/../../assets` and write into `crates/pxui/src/`.

## Traps
- Verify visuals with the user on macOS; scripted capture cannot see flicker.
- Do not commit unless asked.
- Changing `font_atlas::SIZE` or `theme::SCALE` silently breaks layout: derive metrics, never hardcode em. Widgets draw 1:1 in design px; only the presenter applies `SCALE`.
- `panic = "abort"`, `lto = "fat"`: full rebuilds are slow, keep changes batched.
