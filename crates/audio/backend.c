/* backend: the `au_*` surface from src/lib.rs. miniaudio only: one device + one
   decoder for every OS; the decoder is configured to the device's own rate so the
   common case is bit-perfect. Decode runs straight in the audio callback, no
   worker thread, no ring buffer. At EOF, `g_playing` clears and silence pads
   the tail so the UI advances to the next track. */

#define MA_NO_ENCODING
#define MA_NO_RESOURCE_MANAGER
#define MA_NO_NODE_GRAPH
#define MA_NO_ENGINE
#define MA_NO_GENERATION
#define MINIAUDIO_IMPLEMENTATION
#include "miniaudio.h"

#include <string.h>

static ma_device g_dev;
static ma_decoder g_dec, g_next_dec, g_old_dec;
static ma_mutex g_lock;
static int g_dev_ready, g_loaded, g_playing, g_next_ready, g_old_ready, g_advanced;
static ma_uint32 g_rate = 48000, g_ch = 2;

/* Audio thread: pull from the decoder, swap pre-opened next decoder gaplessly at
   EOF, or stop and pad with silence. */
static void data_cb(ma_device *d, void *out, const void *in, ma_uint32 frames) {
  (void)d;
  (void)in;
  float *o = (float *)out;
  ma_uint64 got = 0;
  ma_mutex_lock(&g_lock);
  if (g_loaded && g_playing) {
    ma_decoder_read_pcm_frames(&g_dec, o, frames, &got);
    if (got < frames) {
      if (g_next_ready) {
        if (!g_old_ready) {
          g_old_dec = g_dec;
          g_old_ready = 1;
        } else {
          ma_decoder_uninit(&g_dec);
        }
        g_dec = g_next_dec;
        g_next_ready = 0;
        g_advanced = 1;
        ma_uint64 more = 0;
        ma_decoder_read_pcm_frames(&g_dec, o + got * g_ch, frames - got, &more);
        got += more;
      } else {
        g_playing = 0;
      }
    }
  }
  ma_mutex_unlock(&g_lock);
  if (got < frames) {
    memset(o + got * g_ch, 0, (size_t)(frames - got) * g_ch * sizeof(float));
  }
}

int au_init(void) {
  if (g_dev_ready) return 1;
  if (ma_mutex_init(&g_lock) != MA_SUCCESS) return 0;

  ma_device_config cfg = ma_device_config_init(ma_device_type_playback);
  cfg.playback.format = ma_format_f32;
  cfg.playback.channels = 2;
  cfg.sampleRate = 0; /* device native rate: nothing to resample on the output */
  /* music, not a DAW: a long period means fewer callbacks and less CPU */
  cfg.periodSizeInMilliseconds = 50;
  cfg.dataCallback = data_cb;
  if (ma_device_init(NULL, &cfg, &g_dev) != MA_SUCCESS) {
    ma_mutex_uninit(&g_lock);
    return 0;
  }
  g_rate = g_dev.sampleRate;
  g_ch = g_dev.playback.channels;
  g_dev_ready = 1;
  return 1;
}

static int unload(void) {
  ma_decoder d, n, o;
  int hd, hn, ho;
  ma_mutex_lock(&g_lock);
  d = g_dec; hd = g_loaded; g_loaded = 0;
  n = g_next_dec; hn = g_next_ready; g_next_ready = 0;
  o = g_old_dec; ho = g_old_ready; g_old_ready = 0;
  g_advanced = 0;
  g_playing = 0;
  ma_mutex_unlock(&g_lock);
  if (hd) ma_decoder_uninit(&d);
  if (hn) ma_decoder_uninit(&n);
  if (ho) ma_decoder_uninit(&o);
  return 1;
}

void au_set_next(const char *path) {
  if (!g_dev_ready) return;
  ma_decoder next;
  int has = 0;
  if (path && path[0]) {
    ma_decoder_config dcfg = ma_decoder_config_init(ma_format_f32, g_ch, g_rate);
    has = (ma_decoder_init_file(path, &dcfg, &next) == MA_SUCCESS);
  }
  ma_decoder old_n, old_o;
  int hn, ho;
  ma_mutex_lock(&g_lock);
  old_n = g_next_dec; hn = g_next_ready;
  old_o = g_old_dec; ho = g_old_ready; g_old_ready = 0;
  if (has) {
    g_next_dec = next;
    g_next_ready = 1;
  } else {
    g_next_ready = 0;
  }
  ma_mutex_unlock(&g_lock);
  if (hn) ma_decoder_uninit(&old_n);
  if (ho) ma_decoder_uninit(&old_o);
}

int au_take_advanced(void) {
  ma_decoder old_o;
  int adv, ho;
  ma_mutex_lock(&g_lock);
  adv = g_advanced;
  g_advanced = 0;
  old_o = g_old_dec; ho = g_old_ready; g_old_ready = 0;
  ma_mutex_unlock(&g_lock);
  if (ho) ma_decoder_uninit(&old_o);
  return adv;
}

int au_play(const char *path) {
  if (!g_dev_ready) return 0;
  unload();

  /* f32 + device rate + device channels: the decoder converts only when the
     file disagrees with the output, so 44.1k files on a 44.1k device pass
     through untouched. */
  ma_decoder_config dcfg = ma_decoder_config_init(ma_format_f32, g_ch, g_rate);
  ma_mutex_lock(&g_lock);
  ma_result r = ma_decoder_init_file(path, &dcfg, &g_dec);
  if (r == MA_SUCCESS) g_loaded = 1;
  ma_mutex_unlock(&g_lock);
  if (r != MA_SUCCESS) return 0;

  if (ma_device_start(&g_dev) != MA_SUCCESS) {
    unload();
    return 0;
  }
  g_playing = 1;
  return 1;
}

void au_stop(void) { unload(); }

int au_toggle(void) {
  if (!g_loaded) return 0;
  if (g_playing) {
    ma_device_stop(&g_dev);
    g_playing = 0;
  } else if (ma_device_start(&g_dev) == MA_SUCCESS) {
    g_playing = 1;
  }
  return 1;
}

int au_playing(void) { return g_playing && g_loaded; }

/* Decoder output is already at the device rate, so frames == seconds * rate. */
static double pos_frames(void) {
  ma_uint64 cur = 0;
  ma_mutex_lock(&g_lock);
  if (g_loaded) ma_decoder_get_cursor_in_pcm_frames(&g_dec, &cur);
  ma_mutex_unlock(&g_lock);
  return (double)cur;
}

double au_pos(void) { return g_rate ? pos_frames() / (double)g_rate : 0.0; }

double au_len(void) {
  ma_uint64 len = 0;
  ma_mutex_lock(&g_lock);
  if (g_loaded) ma_decoder_get_length_in_pcm_frames(&g_dec, &len);
  ma_mutex_unlock(&g_lock);
  return g_rate ? (double)len / (double)g_rate : 0.0;
}

int au_seek(double seconds) {
  if (!g_loaded || seconds < 0) return 0;
  ma_uint64 frame = (ma_uint64)(seconds * (double)g_rate);
  ma_mutex_lock(&g_lock);
  ma_result r = ma_decoder_seek_to_pcm_frame(&g_dec, frame);
  ma_mutex_unlock(&g_lock);
  return r == MA_SUCCESS;
}

void au_set_volume(float v) {
  if (g_dev_ready) ma_device_set_master_volume(&g_dev, v);
}

void au_quit(void) {
  unload();
  if (g_dev_ready) {
    ma_device_uninit(&g_dev);
    g_dev_ready = 0;
  }
  ma_mutex_uninit(&g_lock);
}
