// player: transport state over the `fluyer-audio` backend.

use fluyer_audio as audio;

pub enum Poll {
    Same,
    Advanced,
    Ended,
}
pub struct Player {
    pub current: Option<usize>, // index of the loaded track, not the list cursor
    pub playing: bool,
}

impl Player {
    pub fn new() -> Self {
        Self { current: None, playing: false }
    }

    pub fn init(&self) -> bool {
        audio::init()
    }

    pub fn play(&mut self, index: usize, path: &str) -> bool {
        let ok = audio::play(path);
        self.current = Some(index);
        self.playing = audio::is_playing();
        ok
    }

    pub fn set_next(&self, path: Option<&str>) {
        audio::set_next(path);
    }

    /// Resume/pause; returns false when nothing is loaded yet.
    pub fn toggle(&mut self) -> bool {
        if self.progress().1 == 0.0 {
            return false;
        }
        audio::toggle();
        self.playing = audio::is_playing();
        true
    }

    pub fn seek_frac(&mut self, f: f64) {
        let (_, len) = self.progress();
        audio::seek(f * len);
    }

    /// (position, length) in seconds.
    pub fn progress(&self) -> (f64, f64) {
        audio::progress()
    }

    /// Poll the backend; returns `Poll::Advanced` on gapless switch, `Poll::Ended` at EOF.
    pub fn poll(&mut self) -> Poll {
        let adv = audio::take_advanced();
        let playing = audio::is_playing();
        let ended = self.playing && !playing;
        self.playing = playing;
        if adv {
            Poll::Advanced
        } else if ended {
            Poll::Ended
        } else {
            Poll::Same
        }
    }

    pub fn quit(&self) {
        audio::quit()
    }
}
