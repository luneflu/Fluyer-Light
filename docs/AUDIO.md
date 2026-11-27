# Audio (`crates/audio/`)

One flat surface, seconds in/out. No UI, no app model, no winit.

```rust
fluyer_audio::init() -> bool
play(&str) -> bool          set_next(Option<&str>)  take_advanced() -> bool
toggle()                    seek(f64 seconds) -> bool
is_playing() -> bool        progress() -> (pos, len)          quit()
```

## Backend: miniaudio (single path, every OS)
- `vendor/miniaudio.h` vendored (v0.11.26, public domain / MIT-0), compiled by `crates/audio/build.rs` via `cc` — no extra build system, no Rust dep.
- One `ma_device` + one `ma_decoder`. `backend.c` is the only C file (miniaudio vendored in `vendor/`); `src/lib.rs`
  declares the same `au_*` externs on every platform.
- Output backends come free: CoreAudio, WASAPI, ALSA/Pulse, AAudio, OpenSL.
- Built with `MA_NO_ENCODING`, `MA_NO_RESOURCE_MANAGER`, `MA_NO_NODE_GRAPH`,
  `MA_NO_ENGINE`, `MA_NO_GENERATION` → device + decoding only.
- Decoder formats: **WAV, FLAC, MP3** (built in). AAC/M4A/ALAC/WMA/AIFF/Vorbis/
  Opus are *not* decoded — `play()` returns false for them. Add a
  `ma_decoding_backend_vtable` (or an OS decoder) before advertising those.
- Device opens once, at its native rate, f32 stereo (`sampleRate = 0`). The
  decoder is configured to `(f32, device rate, device channels)`, so a file that
  already matches the device is bit-perfect; anything else goes through
  miniaudio's converter (linear resampler — not SoX-grade).
- Decode happens in the audio callback: no worker thread, no ring buffer.
  `ma_mutex` guards the decoder against `seek`/`pos` from the UI thread.
- `periodSizeInMilliseconds = 50`: music, not a DAW. A long period means fewer
  callbacks; measured ~0.3-0.5% CPU for FLAC playback (device at 44.1k). This is
  decode cost, not resampling — a native-rate device adds ~0.15%.
- Gapless EOF: `set_next` pre-opens `g_next_dec` off the audio thread; at EOF `data_cb` swaps `g_dec = g_next_dec` and fills the tail of the period with zero gap, deferring `ma_decoder_uninit` of the old decoder to `take_advanced()` on the UI thread.

## Traps
- The device opens in `init()`, not on first `play()`. Cheap, but it keeps an
  output stream alive; if idle footprint matters again, move it into `play()`.
- `progress().1 == 0.0` means nothing loaded — `Player::toggle` treats it as
  "play the selection" instead of resuming.
- Format gaps are silent: an unsupported file fails `play()` and the UI keeps
  the old track. Log the path when adding decoders.
- Do not read the decoder outside `g_lock`; `au_seek` runs on the UI thread
  while the callback is mid-read.
- Generated/framework crates must not depend on the app; keep
  `use fluyer_audio as audio` inside `core/player.rs`.
- `crates/audio/examples/probe.rs` is a headless smoke test:
  `cargo run -p fluyer-audio --example probe -- <file>...` (prints len/pos/seek).
