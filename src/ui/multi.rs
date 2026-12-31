use super::{
    layout::{Axis, Mode, Rect},
    *,
};
use std::collections::{BTreeMap, VecDeque};

pub(super) enum Start {
    First,
    Empty(Id),
    Play(Id, String, Option<(f64, f64)>),
    Move(Id, Id),
}
pub(super) struct Pane {
    pub id: Id,
    pub state: Value,
    pub host: Option<NativeView>,
}
impl Pane {
    pub fn aspect(&self) -> f32 {
        for field in ["display", "dim"] {
            let pair = &self.state[field];
            if let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                && x > 0.
                && y > 0.
            {
                return (x / y) as f32;
            }
        }
        16. / 9.
    }
    pub fn new(id: Id) -> Self {
        Self {
            id,
            state: Value::Null,
            host: None,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) enum Drag {
    Split(Axis, f32, f32),
    Free(Id, bool, Rect),
    Seek(Id, f32, f32),
    Tile(Id, bool),
}
#[derive(Default)]
pub(super) struct Batch {
    files: VecDeque<(String, Instant)>,
    keep_selection: bool,
    volume: Option<f64>,
    deadline: Option<Instant>,
    play: Option<bool>,
    mute: Option<bool>,
}
#[derive(Default)]
pub(super) struct Board {
    pub mode: Mode,
    pub(super) batch: Batch,
    pub packed: layout::PackedRows,
    pub cuts: Option<(f32, f32)>,
    pub zoom: Option<Id>,
    pub free: BTreeMap<Id, Rect>,
    pub drag: Option<(Drag, f32, f32)>,
    pub hot: Option<Id>,
    pub outside: bool,
    pub menu: bool,
    pub areas: Vec<(Id, Rect)>,
    pub motion: reorder::Motion,
    pub width: f32,
    pub height: f32,
    pub title_hidden: bool,
    pub context_path: Option<String>,
    pub context_entry: Option<(u64, u64)>,
}
impl Board {
    pub fn stop_motion(&mut self) {
        self.drag = None;
        self.motion = Default::default();
    }
}
fn play_one(id: Id, path: String, at: Option<(f64, f64)>, requested_at: Instant) {
    edit(id, |p| {
        if let Some((_, speed)) = at {
            let _ = p.act("speed", &speed.to_string());
        }
        if let Err(e) = p.open_one(path, at.map(|v| v.0), requested_at) {
            p.say(e)
        }
    });
}
fn relocate(id: Id, w: &Window, tx: Queue) {
    let s = session::get(id).unwrap();
    let old = s.tx.replace(tx);
    s.window.set(key(w));
    bind(id, w);
    let _ = old.try_send((id, "departed".into(), String::new()));
}
pub(super) fn start_pane(start: Start, w: &Window, tx: Queue) -> (Id, Option<Id>) {
    if let Start::Move(win, id) = start
        && session::get(id).is_some_and(|s| s.window.get() == win)
    {
        relocate(id, w, tx);
        return (id, Some(win));
    }
    let id = match session::create(key(w), tx) {
        Ok(id) => id,
        Err(error) => {
            eprintln!("Cannot create player: {error}");
            if let Start::Play(win, ..) | Start::Empty(win) | Start::Move(win, _) = start
                && let Some(source) = current(win)
                && session::get(source).is_some()
            {
                edit(source, |p| p.say(error));
            }
            // A viewer without a session is removed by the window loop.
            return (0, None);
        }
    };
    bind(id, w);
    let origin = match start {
        Start::Play(win, path, at) => {
            play_one(id, path, at, Instant::now());
            Some(win)
        }
        Start::Empty(win) => Some(win),
        _ => None,
    };
    (id, origin)
}
impl Viewer {
    pub(super) fn clean(&self, w: &Window) -> bool {
        !full(w)
            && self.board.outside
            && self.board.drag.is_none()
            && self.drag.is_none()
            && !self.volume_drag
            && self.row_drag.is_none()
            && session::count() > 1
            && (self.video() || self.panes.len() > 1)
    }
    pub(super) fn select(&mut self, id: Id, w: &Window) {
        if self.next_open().is_some() {
            self.board.batch.keep_selection = true;
        }
        self.focus_pane(id, w)
    }
    fn focus_pane(&mut self, id: Id, w: &Window) {
        if id == self.picked || !self.panes.iter().any(|p| p.id == id) {
            return;
        }
        if session::get(self.picked).is_some_and(|s| s.window.get() == key(w)) {
            unsafe {
                xplayer_preview(self.picked, -1., 0., false);
                xplayer_overlay(self.picked, c"".as_ptr(), c"".as_ptr());
            }
        }
        self.picked = id;
        self.revision = u64::MAX;
        self.state = self
            .panes
            .iter()
            .find(|pane| pane.id == id)
            .map(|p| p.state.clone())
            .unwrap_or_default();
        self.row_drag = None;
        self.hover = None;
        self.drag = None;
        self.click = None;
        ROUTES.with_borrow_mut(|r| r.insert(key(w), id));
        unsafe { xplayer_select(id) }
        if self.board.zoom.is_some() {
            self.board.zoom = Some(id)
        }
    }
    // Pace creation of independent libmpv clients and decoder sessions. The
    // queue belongs to the window, so closing it discards unstarted opens.
    pub(super) fn next_open(&self) -> Option<Duration> {
        self.board
            .batch
            .deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
    }
    pub(super) fn pump_open(&mut self, w: &Window, cx: &mut Context<Self>) {
        if !self.next_open().is_some_and(|d| d.is_zero()) {
            return;
        }
        let batch = &mut self.board.batch;
        if self.board.drag.is_some() || self.board.motion.front().is_some() || self.drag.is_some() {
            batch.deadline = Some(Instant::now() + Duration::from_millis(40));
            return;
        }
        let (play, mute, volume) = (batch.play, batch.mute, batch.volume);
        if let Some((path, requested_at)) = batch.files.pop_front()
            && let Some(id) = self.add(path, None, w, requested_at)
        {
            if play.is_some() || mute.is_some() || volume.is_some() {
                edit(id, |p| {
                    if let Some(play) = play {
                        let _ = p.set_playing(play);
                    }
                    if let Some(vol) = volume
                        && p.mp.set("volume", vol).is_ok()
                    {
                        p.lib.volume = vol;
                    }
                    if let Some(mute) = mute
                        && p.mp.set("mute", if mute { "yes" } else { "no" }).is_ok()
                    {
                        p.automatic_mute = false;
                    }
                });
            }
            cx.notify();
        }
        if self.board.batch.files.is_empty() {
            self.board.batch = Batch::default();
        } else {
            self.board.batch.deadline = Some(Instant::now() + Duration::from_millis(85));
        }
    }
    fn add(
        &mut self,
        path: String,
        at: Option<(f64, f64)>,
        w: &Window,
        requested_at: Instant,
    ) -> Option<Id> {
        if self.panes.len() == 1 && edit(self.picked, |p| !p.loaded && !p.pending && !p.busy()) {
            play_one(self.picked, path, at, requested_at);
            return Some(self.picked);
        }
        let id = match session::create(key(w), self.tx.clone()) {
            Ok(id) => id,
            Err(e) => {
                edit(self.picked, |p| p.say(e));
                return None;
            }
        };
        bind(id, w);
        play_one(id, path, at, requested_at);
        self.board.stop_motion();
        self.panes.push(Pane::new(id));
        if !self.board.batch.keep_selection {
            self.board.zoom = None;
            self.focus_pane(id, w);
        }
        self.board.cuts = None;
        Some(id)
    }
    fn discard(&mut self, id: Id, w: &mut Window, close: bool) {
        if !self.panes.iter().any(|p| p.id == id) {
            return;
        }
        self.panes.retain(|p| p.id != id);
        self.board.free.remove(&id);
        self.board.stop_motion();
        self.board.zoom = None;
        self.board.cuts = None;
        self.board.hot = None;
        if let Some(first) = self.panes.first() {
            if id == self.picked {
                self.select(first.id, w)
            }
            if self.panes.len() == 1 {
                self.panes[0].host = None;
                self.board.menu = false;
                self.board.areas.clear();
                unsafe { xplayer_single(self.picked) }
            }
        }
        if close {
            let sounding = edit(id, |p| !p.mp.yes("mute"));
            session::close(id);
            if sounding {
                session::fallback_sound()
            } else {
                session::refresh_all()
            }
        }
    }
    fn open_window(&self, start: Start, w: &Window, cx: &mut Context<Self>) {
        let b = w.display(cx).map(|d| {
            let area = d.bounds();
            let mut b = w.bounds();
            b.size.width = b.size.width.min(px(1100.)).min(area.size.width);
            b.size.height = b.size.height.min(px(750.)).min(area.size.height);
            b.origin.x = (b.origin.x + px(32.))
                .min(area.origin.x + area.size.width - b.size.width)
                .max(area.origin.x);
            b.origin.y = (b.origin.y + px(32.))
                .min(area.origin.y + area.size.height - b.size.height)
                .max(area.origin.y);
            b
        });
        new_window(cx, start, b);
    }
    pub(super) fn request(
        &mut self,
        id: Id,
        cmd: &str,
        arg: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if cmd == "departed" {
            self.discard(id, w, false);
            cx.notify();
            return;
        }
        if cmd == "attach" {
            if let Ok(source) = arg.parse::<Id>()
                && let Some(s) = session::get(source)
                && s.window.get() != key(w)
            {
                relocate(source, w, self.tx.clone());
                self.board.stop_motion();
                self.panes.push(Pane::new(source));
                self.board.zoom = None;
                self.board.cuts = None;
                self.select(source, w);
                cx.notify();
                session::refresh_all();
            }
            return;
        }
        if !session::get(id).is_some_and(|s| s.window.get() == key(w)) {
            return;
        }
        if !matches!(
            cmd,
            "refresh" | "pointer-in" | "pointer-out" | "hover" | "leave" | "video-error"
        ) {
            self.select(id, w)
        }
        if cmd == "video-error" {
            edit(id, |p| {
                crate::dispatch(p, cmd, arg);
            });
            return;
        }
        self.action(cmd, arg, w, cx)
    }
    pub(super) fn multi_action(
        &mut self,
        cmd: &str,
        arg: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let id = self.picked;
        match cmd {
            "pointer-in" | "pointer-out" => {
                self.board.outside = cmd == "pointer-out";
                if self.board.outside {
                    self.board.hot = None;
                    self.board.menu = false;
                    if self.drag.is_none() {
                        self.hover = None
                    }
                } else {
                    self.last_motion = Instant::now()
                }
            }
            "ui:recent" | "ui:queue" => {
                self.row_drag = None;
                edit(id, |p| {
                    crate::dispatch(
                        p,
                        "list-switch",
                        if cmd == "ui:recent" { "recent" } else { "0" },
                    )
                });
                if full(w) {
                    self.immersive.reveal(true)
                } else {
                    self.list = true;
                    self.board.outside = false;
                }
            }
            "ui:forget" => {
                if let Some(path) = self.board.context_path.take() {
                    edit(id, |p| crate::dispatch(p, "recent-remove", &path));
                }
            }
            "ui:recent-play" => play_one(id, arg.to_owned(), None, Instant::now()),
            "ui:row-play" | "ui:row-up" | "ui:row-down" | "ui:row-remove" => {
                let Some(path) = self.board.context_path.take() else {
                    return true;
                };
                if let Some((list, entry)) = self.board.context_entry.take() {
                    // An import in another window can re-sort the shared list
                    // while the native context menu is tracking the pointer.
                    edit(id, |p| {
                        let l = &p.lib;
                        let Some(i) = (!l.is_recent() && l.viewing == list)
                            .then(|| {
                                l.viewed()
                                    .items
                                    .iter()
                                    .position(|e| e.added == entry && e.path == path)
                            })
                            .flatten()
                        else {
                            p.say("列表已变更，请重新选择条目");
                            return;
                        };
                        self.selected = i;
                        match cmd {
                            "ui:row-play" => {
                                crate::dispatch(p, "play", &i.to_string());
                            }
                            "ui:row-remove" => {
                                crate::dispatch(p, "remove", &i.to_string());
                            }
                            _ => {
                                let to = if cmd == "ui:row-up" {
                                    i.saturating_sub(1)
                                } else {
                                    (i + 1).min(l.sidebar_count() - 1)
                                };
                                if i != to {
                                    crate::dispatch(p, "move", &format!("{i},{to}"));
                                    self.selected = to;
                                }
                            }
                        }
                    });
                } else if cmd == "ui:row-play" {
                    play_one(id, path, None, Instant::now());
                }
            }
            "ui:new-window" => self.open_window(Start::Empty(key(w)), w, cx),
            "ui:copy-pane" | "ui:copy-window" | "ui:row-pane" | "ui:row-window" => {
                let (path, at) = if cmd.contains("row") {
                    (self.board.context_path.take().unwrap_or_default(), None)
                } else {
                    edit(id, |p| {
                        (
                            p.path().to_owned(),
                            p.loaded.then(|| (p.mp.num("time-pos"), p.lib.speed)),
                        )
                    })
                };
                if path.is_empty() {
                    present(id, "ui:panes")
                } else if cmd.ends_with("pane") {
                    self.add(path, at, w, Instant::now());
                    if cmd == "ui:row-pane" {
                        self.select(id, w)
                    }
                } else {
                    self.open_window(Start::Play(key(w), path, at), w, cx)
                }
            }
            "add-panes" => {
                if let Ok(paths) = serde_json::from_str::<Vec<String>>(arg) {
                    let pace = paths.len() > 2 || self.next_open().is_some();
                    let files = paths.into_iter().filter(|s| !crate::library::subtitle(s));
                    if pace {
                        // A history clear during startup also covers the queued files.
                        self.board
                            .batch
                            .files
                            .extend(files.map(|path| (path, Instant::now())));
                        self.board.batch.deadline.get_or_insert_with(Instant::now);
                    } else {
                        for path in files {
                            self.add(path, None, w, Instant::now());
                        }
                    }
                }
            }
            "ui:detach" if self.panes.len() == 1 => edit(id, |p| p.say("当前画面已在独立窗口")),
            "ui:detach" => self.open_window(Start::Move(key(w), id), w, cx),
            "ui:back" => {
                if let Some(dest) = self.origin.and_then(current) {
                    session::post(dest, "attach", &id.to_string())
                } else {
                    edit(id, |p| p.say("原窗口已关闭"))
                }
            }
            "ui:close-pane" if self.panes.len() == 1 => w.remove_window(),
            "ui:close-pane" => self.discard(id, w, true),
            "ui:layout-menu" => self.board.menu = !self.board.menu,
            "ui:exitfull" if self.board.motion.target().is_some() => {
                self.board.drag = None;
                self.board.motion.release(&self.board.areas, Instant::now());
                self.board.hot = Some(self.picked);
            }
            "ui:exitfull" if self.board.menu => self.board.menu = false,
            "ui:exitfull" if self.board.zoom.is_some() => self.board.zoom = None,
            "ui:zoom" if self.panes.len() > 1 => {
                self.board.stop_motion();
                self.board.zoom = if self.board.zoom == Some(id) {
                    None
                } else {
                    Some(id)
                }
            }
            "ui:zoom" => {
                self.action("ui:fullscreen", "", w, cx);
            }
            "ui:reset" => {
                self.board.stop_motion();
                self.board.cuts = None;
                self.board.zoom = None;
                self.board.free.clear()
            }
            "ui:all" if self.panes.len() == 1 && self.next_open().is_none() => {
                self.action("pause", "", w, cx);
            }
            "ui:all" => {
                let play = if self.next_open().is_some() {
                    !self.board.batch.play.unwrap_or(true)
                } else {
                    !self.panes.iter().any(|p| p.state["pause"] == false)
                };
                if self.next_open().is_some() {
                    self.board.batch.play = Some(play);
                }
                for pane in &self.panes {
                    edit(pane.id, |p| {
                        let _ = p.set_playing(play);
                    });
                }
            }
            "ui:master" => {
                let mute = self.panes.iter().any(|p| p.state["mute"] == false);
                if self.next_open().is_some() {
                    self.board.batch.mute = Some(mute);
                }
                for pane in &self.panes {
                    edit(pane.id, |p| {
                        if p.mp.set("mute", if mute { "yes" } else { "no" }).is_ok() {
                            p.automatic_mute = false;
                        }
                    });
                }
            }
            "ui:volume" if self.panes.len() > 1 || self.next_open().is_some() => {
                if let Ok(value) = arg.parse::<f64>() {
                    let vol = value.clamp(0., 200.);
                    if self.next_open().is_some() {
                        self.board.batch.volume = Some(vol);
                    }
                    for pane in &self.panes {
                        edit(pane.id, |p| {
                            if p.mp.set("volume", vol).is_ok() {
                                p.lib.volume = vol;
                            }
                        });
                    }
                }
            }
            "ui:volume" => edit(id, |p| {
                let _ = p.act("volume", arg);
            }),
            "ui:fit" => {
                edit(id, |p| {
                    let _ =
                        p.mp.set("panscan", if p.mp.num("panscan") > 0. { "0" } else { "1" });
                });
            }
            _ if cmd.starts_with("ui:layout:") => {
                if let Ok(n) = cmd[10..].parse::<usize>()
                    && let Some((m, _)) = Mode::ALL.get(n)
                {
                    self.board.menu = false;
                    self.board.stop_motion();
                    self.board.mode = *m;
                    self.board.cuts = None;
                    self.board.zoom = None;
                    self.board.free.clear();
                }
            }
            _ => return false,
        }
        if !matches!(cmd, "pointer-in" | "pointer-out") {
            self.click = None;
            self.last_motion = Instant::now();
        }
        cx.notify();
        true
    }
    pub(super) fn poll_panes(&mut self, current: &Value, fill: bool) -> (bool, bool, bool) {
        let mut playing = false;
        let mut busy = false;
        let mut changed = false;
        if self.panes.len() == 1 {
            return (false, false, false);
        }
        for pane in &mut self.panes {
            let state = if pane.id == self.picked {
                current.clone()
            } else {
                edit(pane.id, |p| {
                    p.fullscreen_tile(fill && self.board.zoom != Some(pane.id));
                    let state = p.state();
                    busy |= p.busy();
                    playing |= state["pause"] == false;
                    p.mp.retry_pending_frame();
                    state
                })
            };
            // Loading a video, finishing it and pausing must update the
            // native layer even if controls are hidden in another window.
            changed |= if self.hidden || self.board.hot.unwrap_or(self.picked) != pane.id {
                ["phase", "pause", "title", "error", "dim", "display", "mute"]
                    .iter()
                    .any(|key| pane.state[*key] != state[*key])
            } else {
                pane.state != state
            };
            if pane.id != self.picked && pane.state["notice"] != state["notice"] {
                unsafe {
                    xplayer_overlay(
                        pane.id,
                        c(state["notice"].as_str().unwrap_or("")).as_ptr(),
                        c"".as_ptr(),
                    )
                }
            }
            pane.state = state;
        }
        (playing, busy, changed)
    }
}
