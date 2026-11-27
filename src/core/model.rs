// model: the app's semantic state and the actions that change it. No pixels, no
// geometry, no OS. A UI projects this; it never owns it.
//
// `tracks` is the library; `view` is the filtered index list the list widget
// shows, so every cursor/scroll index below is a *view* index. `player.current`
// stays a track index so a playing track survives a query change.

use crate::core::library;
use crate::core::player::Player;

pub struct Model {
    pub tracks: Vec<String>,
    pub view: Vec<usize>,        // filtered indices into `tracks`
    pub selected: Option<usize>, // list cursor; index into `view`
    pub offset: i32,             // scroll offset in pixels
    limit: i32,                  // max offset; the UI owns the geometry
    query: String,
    pub player: Player,
}

/// Everything the app can be told to do, independent of input devices.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Select(usize),
    Step(i32), // prev/next relative to the playing track
    Move(i32),     // move the list cursor only
    Scroll(i32),   // wheel pixels: positive scrolls down
    Toggle,    // play/pause
    Play,      // start the selected track
    Seek(f64), // 0..1
    Tick,
    Quit,
}

/// What a redraw has to cover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Changed {
    Nothing,
    Progress, // seek strip only
    Full,
    Quit,
}

impl Model {
    pub fn new(tracks: Vec<String>) -> Self {
        let view: Vec<usize> = (0..tracks.len()).collect();
        let selected = if view.is_empty() { None } else { Some(0) };
        Self {
            tracks,
            view,
            selected,
            offset: 0,
            limit: 0,
            query: String::new(),
            player: Player::new(),
        }
    }

    /// Rows currently listed (filtered).
    pub fn len(&self) -> usize {
        self.view.len()
    }

    pub fn track(&self, view_i: usize) -> Option<&String> {
        self.tracks.get(*self.view.get(view_i)?)
    }

    /// Track index of a view row.
    pub fn track_index(&self, view_i: usize) -> Option<usize> {
        self.view.get(view_i).copied()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Case-insensitive filter on the track label. Returns true when the view
    /// changed (the caller rebuilds rows and remaps scroll).
    pub fn set_query(&mut self, q: &str) -> bool {
        if self.query == q {
            return false;
        }
        let keep = self.selected.and_then(|i| self.view.get(i).copied());
        self.query = q.to_string();
        let needle = q.to_lowercase();
        self.view = (0..self.tracks.len())
            .filter(|&i| {
                needle.is_empty()
                    || library::label(&self.tracks[i]).to_lowercase().contains(&needle)
            })
            .collect();
        // Keep the cursor on the same track when it survived the filter.
        self.selected = match keep {
            Some(t) => self.view.iter().position(|&i| i == t),
            None => None,
        }
        .or(if self.view.is_empty() { None } else { Some(0) });
        self.clamp_offset();
        true
    }

    /// Position in `view` of the playing track, if it is listed.
    pub fn playing_view(&self) -> Option<usize> {
        let cur = self.player.current?;
        self.view.iter().position(|&i| i == cur)
    }

    /// Largest offset the list can scroll to. The UI derives it from the
    /// viewport and row stride, so core never sees geometry.
    pub fn set_scroll_limit(&mut self, limit: i32) {
        self.limit = limit.max(0);
        self.clamp_offset();
    }

    /// Set the scroll position (clamped to the current limit).
    pub fn set_offset(&mut self, px: i32) {
        self.offset = px;
        self.clamp_offset();
    }

    fn clamp_offset(&mut self) {
        self.offset = self.offset.clamp(0, self.limit);
    }

    pub fn current_path(&self) -> Option<&String> {
        self.player.current.and_then(|i| self.tracks.get(i))
    }

    /// (track index, path) of the cursor row.
    pub fn selected_path(&self) -> Option<(usize, &String)> {
        let track = self.track_index(self.selected?)?;
        Some((track, self.tracks.get(track)?))
    }

    pub fn update(&mut self, a: Action) -> Changed {
        match a {
            Action::Quit => Changed::Quit,
            Action::Move(d) => {
                if self.move_cursor(d) {
                    Changed::Full
                } else {
                    Changed::Nothing
                }
            }
            Action::Scroll(d) => {
                let before = self.offset;
                self.set_offset(self.offset + d);
                if self.offset == before {
                    Changed::Nothing
                } else {
                    Changed::Full
                }
            }
            Action::Step(d) => {
                let n = self.len() as i32;
                if n == 0 {
                    return Changed::Nothing;
                }
                let cur = self.playing_view().or(self.selected).unwrap_or(0) as i32;
                let next = (cur + d).clamp(0, n - 1) as usize;
                self.selected = Some(next);
                self.play_selected()
            }
            Action::Select(i) => {
                if i >= self.len() {
                    return Changed::Nothing;
                }
                self.selected = Some(i);
                self.play_selected()
            }
            Action::Play => self.play_selected(),
            Action::Toggle => {
                if !self.player.toggle() {
                    return self.play_selected(); // nothing loaded yet
                }
                Changed::Full
            }
            Action::Seek(f) => {
                self.player.seek_frac(f);
                Changed::Progress
            }
            Action::Tick => {
                let switched = self.player.poll();
                if switched {
                    Changed::Full
                } else if self.player.playing {
                    Changed::Progress
                } else {
                    Changed::Nothing
                }
            }
        }
    }

    fn move_cursor(&mut self, d: i32) -> bool {
        let n = self.len() as i32;
        if n == 0 {
            return false;
        }
        let cur = self.selected.unwrap_or(0) as i32;
        let next = (cur + d).clamp(0, n - 1) as usize;
        if Some(next) == self.selected {
            return false;
        }
        self.selected = Some(next);
        true
    }

    fn play_selected(&mut self) -> Changed {
        let Some((track, path)) = self.selected_path() else { return Changed::Nothing };
        let path = path.clone();
        let ok = self.player.play(track, &path);
        let (_, len) = self.player.progress();
        println!("play {ok}: {path} ({len:.1}s)");
        Changed::Full
    }
}
