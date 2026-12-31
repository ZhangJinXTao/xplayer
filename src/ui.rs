//! Xplayer's primary window. GPUI paints controls, libmpv presents only new video frames.
use crate::library::{basename, clock};
use async_channel::Receiver;
use futures::future::{Either, select};
use gpui::{prelude::*, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::PathBuf,
    time::{Duration, Instant},
};
mod automation;
mod controls;
mod icons;
mod immersive;

use crate::session::{self, Id, Queue, Request, edit};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
mod layout;
mod multi;
mod reorder;
use multi::{Board, Pane, Start};

unsafe extern "C" {
    fn xplayer_background_test();
    fn xplayer_drain();
    fn xplayer_bind(id: Id, root: *mut c_void);
    fn xplayer_select(id: Id);
    fn xplayer_pointer_inside(id: Id) -> bool;
    fn xplayer_single(id: Id);
    fn xplayer_host(id: Id) -> *mut c_void;
    pub(crate) fn xplayer_shutdown(id: Id);
    fn xplayer_present(id: Id, cmd: *const c_char);
    fn xplayer_viewport(
        id: Id,
        top: f64,
        bottom: f64,
        side: f64,
        video: bool,
        playing: bool,
        fullscreen: bool,
        hide_cursor: bool,
    );
    fn xplayer_tile(id: Id, width: f64, height: f64, video: bool, playing: bool, resizing: bool);
    fn xplayer_overlay(id: Id, notice: *const c_char, details: *const c_char);
    fn xplayer_preview(id: Id, seconds: f64, x: f64, reset: bool);
    fn xplayer_probe(id: Id, path: *const c_char) -> *const c_char;
}
thread_local! {
    static ROUTES:RefCell<HashMap<Id,Id>>=RefCell::new(HashMap::new());
    static KEY:Cell<Id>=const{Cell::new(0)};
    static EARLY:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
}
fn key(w: &Window) -> Id {
    w.window_handle().window_id().as_u64()
}
fn current(win: Id) -> Option<Id> {
    ROUTES.with_borrow(|r| r.get(&win).copied())
}
fn send(w: &Window, cmd: &str, arg: &str) {
    if let Some(id) = current(key(w)) {
        session::post(id, cmd, arg)
    }
}
fn background() -> bool {
    ["XPLAYER_BACKGROUND", "XPLAYER_SMOKE_DIR", "XPLAYER_DATA"]
        .iter()
        .all(|k| std::env::var_os(k).is_some())
}
fn bind(id: Id, w: &Window) {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(w).unwrap().as_raw()
    else {
        unreachable!()
    };
    unsafe { xplayer_bind(id, handle.ns_view.as_ptr()) }
}
fn c(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}
fn present(id: Id, cmd: &str) {
    if background() {
        automation::record_popup(id, cmd);
        return;
    }
    unsafe { xplayer_present(id, c(cmd).as_ptr()) }
}
fn full(w: &Window) -> bool {
    w.is_fullscreen()
        || w.is_simple_fullscreen()
        || automation::FULL.with(|f| f.get() == Some(key(w)))
}
fn key_name(k: &Keystroke) -> String {
    let key = match k.key.as_str() {
        "enter" => "return",
        "escape" => "esc",
        "pageup" => "pgup",
        "pagedown" => "pgdn",
        " " => "space",
        key => key,
    };
    let m = k.modifiers;
    let mut out = String::new();
    for (flag, name) in [
        (m.platform, "cmd-"),
        (m.control, "ctrl-"),
        (m.alt, "alt-"),
        (m.shift && key != "+", "shift-"),
    ] {
        if flag {
            out.push_str(name)
        }
    }
    out.push_str(key);
    out
}
fn open_paths(paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    if let Some(id) =
        current(KEY.get()).or_else(|| ROUTES.with_borrow(|r| r.values().next().copied()))
    {
        session::post(id, "open", &json!(paths).to_string())
    } else {
        EARLY.with_borrow_mut(|q| q.extend(paths))
    }
}
pub(super) fn run() {
    let mut app = gpui_platform::application().with_assets(icons::Symbols);
    if background() {
        app = app.with_windowing(WindowingRequest::Headless)
    }
    app.on_open_urls(|urls| {
        open_paths(
            urls.into_iter()
                .map(|s| {
                    url::Url::parse(&s)
                        .ok()
                        .and_then(|u| u.to_file_path().ok())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or(s)
                })
                .collect(),
        )
    });
    app.run(|cx| {
        if background() {
            unsafe { xplayer_background_test() }
        }
        cx.on_app_quit(|_| {
            for s in session::all().into_iter().rev() {
                session::close(s.id)
            }
            unsafe { xplayer_drain() }
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, id| {
            let win = id.as_u64();
            ROUTES.with_borrow_mut(|r| r.remove(&win));
            let restore_sound = session::all()
                .iter()
                .any(|s| s.window.get() == win && !s.player.borrow().mp.yes("mute"));
            for s in session::all()
                .into_iter()
                .rev()
                .filter(|s| s.window.get() == win)
            {
                session::close(s.id)
            }
            if restore_sound {
                session::fallback_sound()
            } else {
                session::refresh_all();
            }
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        new_window(cx, Start::First, None);
    });
}
fn new_window(cx: &mut App, start: Start, bounds: Option<Bounds<Pixels>>) {
    let first = matches!(start, Start::First);
    let test = first.then(automation::Script::load).flatten();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(
            bounds.unwrap_or_else(|| Bounds::centered(None, size(px(1000.), px(650.)), cx)),
        )),
        titlebar: Some(TitlebarOptions {
            title: Some("Xplayer".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(15.), px(14.))),
        }),
        window_min_size: Some(size(px(640.), px(370.))),
        app_id: Some("local.xplayer.player".into()),
        focus: !background(),
        show: !background(),
        ..Default::default()
    };
    let (tx, rx) = async_channel::unbounded();
    let task = cx.open_window(options, move |w, cx| {
        cx.new(|cx| Viewer::new(w, cx, tx, start))
    });
    cx.spawn(async move |cx| {
        let window = match task.await {
            Ok(window) => window,
            Err(e) => {
                eprintln!("Cannot open window: {e}");
                return;
            }
        };
        if first {
            let mut paths = EARLY.take();
            paths.extend(
                std::env::args()
                    .skip(1)
                    .filter(|a| !a.starts_with('-'))
                    .map(|a| {
                        if a.contains("://") || a.starts_with('/') {
                            a
                        } else {
                            std::env::current_dir()
                                .unwrap_or_default()
                                .join(a)
                                .to_string_lossy()
                                .into_owned()
                        }
                    }),
            );
            open_paths(paths);
            if !background()
                && (test.is_none() || std::env::var_os("XPLAYER_TEST_FOREGROUND").is_some())
            {
                cx.update(|cx| cx.activate(true))
            }
            if let Some(test) = test {
                test.start(window, cx);
            }
        }
        update_loop(window, rx, cx).await;
    })
    .detach();
}
// Sleep until input when idle. A deadline is used for progress, previews, loading and OSD only.
async fn update_loop(window: WindowHandle<Viewer>, rx: Receiver<Request>, cx: &mut AsyncApp) {
    let mut delay = Some(Duration::ZERO);
    let offscreen = background();
    loop {
        let request = if let Some(d) = delay {
            let timer = cx.background_executor().timer(d);
            match select(Box::pin(rx.recv()), Box::pin(timer)).await {
                Either::Left((Ok(cmd), _)) => Some(cmd),
                Either::Right(_) => None,
                _ => break,
            }
        } else {
            rx.recv().await.ok()
        };
        let Ok(next) = window.update(cx, |view, w, cx| {
            if !view.panes.is_empty()
                && let Some((id, cmd, arg)) = request
            {
                view.request(id, &cmd, &arg, w, cx);
            }
            if view.panes.is_empty() {
                w.remove_window();
                return None;
            }
            view.refresh(w, cx)
        }) else {
            break;
        };
        if offscreen {
            // Hidden windows receive no display-link ticks. Exercise layout and
            // hit testing without presenting the window or reading any pixels.
            let _ = AnyWindowHandle::from(window).update(cx, |_, w, cx| {
                w.refresh();
                w.draw(cx).clear(cx);
            });
        }
        delay = next;
    }
}
struct Viewer {
    picked: Id,
    panes: Vec<Pane>,
    board: Board,
    tx: Queue,
    origin: Option<Id>,
    focus: FocusHandle,
    state: Value,
    revision: u64,
    list: bool,
    selected: usize,
    row_drag: Option<(usize, usize)>,
    list_scroll: UniformListScrollHandle,
    hidden: bool,
    immersive: immersive::Immersive,
    last_motion: Instant,
    click: Option<Instant>,
    covers: controls::Covers,
    hover: Option<f32>,
    drag: Option<f32>,
    volume_drag: bool,
    marks: Vec<f64>,
    preview_at: Option<f32>,
    preview_until: Instant,

    last_scroll: Instant,
}
impl Viewer {
    fn new(w: &mut Window, cx: &mut Context<Self>, tx: Queue, start: Start) -> Self {
        let win = key(w);
        let (id, origin) = multi::start_pane(start, w, tx.clone());
        if id != 0 {
            ROUTES.with_borrow_mut(|r| r.insert(win, id));
            KEY.set(win);
            unsafe { xplayer_select(id) }
            cx.observe_window_activation(w, |v, w, _| {
                if w.is_window_active() {
                    KEY.set(key(w));
                    unsafe { xplayer_select(v.picked) }
                }
            })
            .detach();
        }
        session::refresh_all();
        cx.on_release(|v, cx| v.covers.clear(cx)).detach();
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let now = Instant::now();
        Self {
            picked: id,
            panes: if id == 0 { vec![] } else { vec![Pane::new(id)] },
            board: Board {
                outside: !unsafe { xplayer_pointer_inside(id) },
                ..Default::default()
            },
            tx,
            origin,
            focus,
            state: Value::Null,
            revision: u64::MAX,
            list: false,
            selected: 0,
            row_drag: None,
            list_scroll: UniformListScrollHandle::new(),
            hidden: false,
            immersive: Default::default(),
            last_motion: now,
            click: None,
            covers: Default::default(),
            hover: None,
            drag: None,
            volume_drag: false,
            marks: vec![],
            preview_at: None,
            preview_until: now,

            last_scroll: now,
        }
    }
    fn video(&self) -> bool {
        self.state["phase"] == "video"
    }
    fn active(&self) -> usize {
        self.state["list_index"].as_u64().unwrap_or(0) as usize
    }
    fn count(&self) -> usize {
        self.state["list_count"].as_u64().unwrap_or(0) as usize
    }
    fn duration(&self) -> f64 {
        self.state["duration"].as_f64().unwrap_or_default()
    }
    fn target_row(&mut self) -> bool {
        let target = edit(self.picked, |p| {
            if p.lib.is_recent() {
                return None;
            }
            let e = p.lib.viewed().items.get(self.selected)?;
            Some(((p.lib.viewing, e.added), e.path.clone()))
        });
        (self.board.context_entry, self.board.context_path) = target.unzip();
        self.board.context_entry.is_some()
    }
    fn action(&mut self, cmd: &str, arg: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.multi_action(cmd, arg, w, cx) {
            return;
        }
        if cmd == "refresh" {
            return;
        }
        if !matches!(cmd, "surface-click" | "surface-double" | "hover" | "leave") {
            self.click = None;
        }
        if cmd != "hover" && cmd != "leave" {
            self.last_motion = Instant::now();
        }
        match cmd {
            "key" => {
                let op = edit(self.picked, |p| p.key(arg));
                if !op.is_empty() {
                    self.action(&op, "", w, cx)
                }
                return;
            }
            "pause"
                if self.state["count"] == 0
                    && self.state["pause"] != false
                    && !self.video()
                    && self.state["phase"] != "music" =>
            {
                present(self.picked, "ui:open")
            }
            "ui:fullscreen" | "ui:exitfull" => {
                if background() {
                    let next = (cmd == "ui:fullscreen" && !full(w)).then(|| key(w));
                    automation::FULL.with(|v| v.set(next));
                } else if w.is_fullscreen() {
                    w.toggle_fullscreen()
                } else if cmd == "ui:fullscreen" || w.is_simple_fullscreen() {
                    w.toggle_simple_fullscreen()
                }
                self.hover = None;
            }
            "ui:list" | "ui:closeList" => {
                let show = cmd != "ui:closeList" && !self.list_open(w);
                if full(w) {
                    self.immersive.reveal(show);
                } else {
                    self.list = show;
                }
                if show && self.count() > 0 && self.state["recent_view"] != true {
                    self.list_scroll
                        .scroll_to_item(self.active(), ScrollStrategy::Top);
                }
            }
            "ui:menu:manage" => {
                self.target_row();
                present(self.picked, cmd);
            }
            "ui:remove" => {
                if self.target_row() {
                    self.multi_action("ui:row-remove", "", w, cx);
                }
            }
            "leave" => {
                self.hover = None;
                self.drag = None;
            }
            "hover" => {}
            "surface-click" => {
                self.click = Some(Instant::now() + Duration::from_millis(260));
            }
            "surface-double" => {
                self.click = None;
                self.action("ui:fullscreen", "", w, cx);
                return;
            }
            _ if cmd.starts_with("ui:size") => {
                let scale = cmd[7..].parse::<f32>().unwrap_or(1.);
                let (vw, vh) = edit(self.picked, |p| p.dims);
                if vw > 0 && !full(w) {
                    let max = w
                        .display(cx)
                        .map(|d| d.bounds().size)
                        .unwrap_or(w.viewport_size());
                    w.resize(size(
                        px(vw as f32 * scale + if self.list { SIDE } else { 0. }).min(max.width),
                        px(vh as f32 * scale + HEADER + FOOT).min(max.height),
                    ));
                }
            }
            _ if cmd.starts_with("ui:") => present(self.picked, cmd),
            _ => edit(self.picked, |p| {
                crate::dispatch(p, cmd, arg);
            }),
        }
        cx.notify();
    }
    fn refresh(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<Duration> {
        self.sync_fullscreen(w);
        let now = Instant::now();
        if self.click.is_some_and(|t| t <= now) {
            self.click = None;
            self.action("pause", "", w, cx)
        }
        self.pump_open(w, cx);
        let fill = full(w) && self.panes.len() > 1 && self.board.mode == layout::Mode::Auto;
        let (state, mut busy, sleep) = edit(self.picked, |p| {
            p.fullscreen_tile(fill && self.board.zoom != Some(self.picked));
            (p.state(), p.busy(), p.sleep)
        });
        let (extra_playing, extra_busy, tiles_changed) = self.poll_panes(&state, fill);
        if !self.list_open(w) || state["recent_view"] != true || state["list_count"] == 0 {
            self.covers.clear(cx);
        } else if state["revision"] != self.state["revision"]
            || state["list_count"] != self.state["list_count"]
        {
            edit(self.picked, |p| self.covers.retain(&p.lib.recent, cx));
        }
        busy |= extra_busy;
        if tiles_changed {
            cx.notify()
        }
        let changed = self.state != state;
        let overlay_changed = ["detail", "notice", "buffering", "record", "exporting"]
            .iter()
            .any(|k| self.state[*k] != state[*k]);
        let rev = state["revision"].as_u64().unwrap_or_default();
        let switch = self.revision != rev;
        let new_media = state["title"] != self.state["title"];
        let list_switch = self.state["viewing"] != state["viewing"]
            || self.state["recent_view"] != state["recent_view"];
        let old_phase = self.state["phase"].clone();
        self.state = state;
        if new_media || switch {
            self.hover = None;
            self.drag = None;
            let title = self.state["title"].as_str().unwrap_or_default();
            w.set_window_title(if title.is_empty() { "Xplayer" } else { title });
        }
        if switch || list_switch {
            self.revision = rev;
            self.marks = edit(self.picked, |p| {
                p.lib
                    .marks
                    .get(p.path())
                    .into_iter()
                    .flatten()
                    .map(|m| m.pos)
                    .collect()
            });
            if list_switch {
                self.row_drag = None;
            }
            if new_media || list_switch || self.selected >= self.count() {
                self.selected = self.active()
            }
            if self.list_open(w) && self.count() > 0 && self.state["recent_view"] != true {
                self.list_scroll
                    .scroll_to_item(self.selected, ScrollStrategy::Center);
            }
        }
        let playing = self.state["pause"] == false || extra_playing;
        // While paused, arm a single deadline so a visible bar never covers
        // the subtitle indefinitely. Stable hidden/paused playback stays idle.
        let hide_delay = self.hide_delay(w);
        let hide = self.clean(w) || hide_delay.is_some_and(|d| d.is_zero());
        if hide != self.hidden {
            self.hidden = hide;
            cx.notify();
        }
        if self.state["end"] == 2 {
            cx.quit();
            return None;
        }
        let preview = if self.panes.len() == 1 && self.video() && !hide && self.duration() > 0. {
            self.hover
        } else {
            None
        };
        if self.preview_at != preview || switch {
            self.preview_at = preview;
            self.preview_until = now + Duration::from_secs(2);
        }
        if let Some(t) = preview {
            let x = INSET + t * (f32::from(w.viewport_size().width) - 2. * INSET);
            unsafe {
                xplayer_preview(
                    self.picked,
                    (t as f64 * self.duration()).min(self.duration() - 0.05),
                    x.into(),
                    switch,
                )
            }
        } else {
            unsafe { xplayer_preview(self.picked, -1., 0., false) }
        }
        if self.immersive.tick(now) {
            cx.notify();
        }
        // GPUI can skip presents while covered. Keep the independent video layer aligned anyway.
        self.sync_layers(w);
        if self.video() {
            edit(self.picked, |p| p.mp.retry_pending_frame());
        }
        // Full-screen playback with hidden controls only needs libmpv presents.
        if changed && (!hide || switch || old_phase != self.state["phase"] || overlay_changed) {
            cx.notify();
        }
        let mut wait = if busy {
            Some(35u64)
        } else if playing {
            Some(if hide {
                350
            } else if self.video() {
                // Keep the thumb from jumping on short clips. Long movies need
                // fewer UI updates. Video frame delivery is independent.
                let speed = self.state["speed"].as_f64().unwrap_or(1.);
                let width = f32::from(w.viewport_size().width).max(1.) as f64;
                (self.duration() * 2000. / (speed * width)).clamp(90., 160.) as u64
            } else {
                350
            })
        } else {
            None
        };
        let mut cap = |ms| wait = Some(wait.unwrap_or(ms).min(ms));
        if let Some(until) = self.next_open() {
            cap((until.as_millis() as u64).max(1));
        }
        if let Some(remaining) = hide_delay
            && !hide
        {
            cap((remaining.as_millis() as u64).max(1));
        }
        if preview.is_some() && now < self.preview_until {
            cap(85)
        }
        if let Some(t) = self.click {
            cap((t.saturating_duration_since(now).as_millis() as u64).max(1))
        }
        if !self.state["notice"].as_str().unwrap_or("").is_empty() {
            cap(250)
        }
        if sleep.is_some() {
            cap(1000)
        }
        wait.map(Duration::from_millis)
    }
}
const HEADER: f32 = 40.;
const FOOT: f32 = 82.;
const MULTI_FOOT: f32 = 52.;
const SIDE: f32 = 300.;
const INSET: f32 = 18.;

#[cfg(test)]
mod tests {
    use super::{Keystroke, key_name};
    #[test]
    fn shortcut_translation() {
        let mut stroke = Keystroke::default();
        for (key, expected) in [
            ("enter", "return"),
            ("escape", "esc"),
            (" ", "space"),
            ("pageup", "pgup"),
            ("pagedown", "pgdn"),
        ] {
            stroke.key = key.into();
            assert_eq!(key_name(&stroke), expected);
        }
        stroke.modifiers.platform = true;
        stroke.modifiers.shift = true;
        stroke.key = "o".into();
        assert_eq!(key_name(&stroke), "cmd-shift-o");
    }
}
