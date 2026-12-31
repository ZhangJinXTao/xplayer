use crate::playlist::{Order, Playlist, sort_series};
use crate::{library::*, mpv::*};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
pub type Status = Result<(), String>;
pub const MODES: [&str; 4] = ["顺序播放", "列表循环", "单曲循环", "随机播放"];

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
const DIRECT: &str = "videotoolbox,videotoolbox-copy";
const COPY: &str = "videotoolbox-copy";

fn decoder(hardware: bool, needs_pixels: bool) -> &'static str {
    match (hardware, needs_pixels) {
        (false, _) => "no",
        (true, true) => COPY,
        (true, false) => DIRECT,
    }
}
struct Import {
    requested_at: Instant,
    files: Receiver<Vec<String>>,
    append_to: Option<u64>,
    autoplay: bool,
    focus: String,
}

pub struct Player {
    pub mp: Mpv,
    pub primary: bool,
    pub needs_save: bool,
    pub lists_changed: bool,
    pub automatic_mute: bool,
    window_panscan: Option<f64>,
    gaps: crate::gaps::Watch,
    pub initial_seek: Option<f64>,
    pub lib: Library,
    pub loaded: bool,
    pub paused: bool,
    pub pending: bool,
    pub error: String,
    pub a: Option<f64>,
    pub b: Option<f64>,
    pub dims: (usize, usize),
    pub title: String,
    pub revision: u64,
    pub filters: std::collections::BTreeSet<String>,
    pub record: bool,
    record_start: Option<f64>,
    pub info: bool,
    pub media_info: String,

    pub end_action: u8,
    pub sleep: Option<Instant>,
    pub is_audio: bool,
    pub eof: bool,
    start: i64,
    wanted: i64,
    requested_at: Instant,
    starting: Option<Instant>,
    save_timer: Instant,
    notice: (String, Instant),
    export: Option<Receiver<String>>,
    imports: std::collections::VecDeque<Import>,
    pub last_error: String,
    pixel_commands: Vec<String>,
    readback_since: Option<Instant>,
}
impl Player {
    pub fn new(id: u64, lib: Library) -> Result<Self, String> {
        let mp = Mpv::new(id)?;
        for (k, v) in [
            ("volume", lib.volume.to_string()),
            ("speed", lib.speed.to_string()),
            ("hwdec", decoder(lib.hardware, false).into()),
            ("sub-scale", lib.sub_size.to_string()),
            ("slang", lib.sub_lang.clone()),
            ("alang", lib.audio_lang.clone()),
        ] {
            let _ = mp.set(k, v);
        }
        Ok(Self {
            mp,
            lib,
            primary: false,
            needs_save: false,
            lists_changed: false,
            automatic_mute: false,
            window_panscan: None,
            gaps: Default::default(),
            initial_seek: None,
            loaded: false,
            paused: true,
            pending: false,
            error: String::new(),
            a: None,
            b: None,
            dims: (0, 0),
            title: String::new(),
            revision: 0,
            filters: Default::default(),
            record: false,
            record_start: None,
            info: false,
            media_info: String::new(),

            end_action: 0,
            sleep: None,
            is_audio: false,
            eof: false,
            start: 0,
            wanted: -1,
            requested_at: Instant::now(),
            starting: None,
            save_timer: Instant::now(),
            notice: (String::new(), Instant::now()),
            export: None,
            imports: Default::default(),
            last_error: String::new(),
            pixel_commands: vec![],
            readback_since: None,
        })
    }
    pub fn path(&self) -> &str {
        self.lib
            .current()
            .items
            .get(self.lib.current().index)
            .map(|e| e.path.as_str())
            .unwrap_or("")
    }
    pub fn say(&mut self, msg: impl Into<String>) {
        self.notice = (msg.into(), Instant::now());
    }
    pub fn save(&mut self) {
        if self.primary && self.revision > 0 && self.lib.can_remember(self.requested_at) {
            self.lib.last = self.lib.temporary.paths();
            self.lib.index = self.lib.temporary.index;
        }
        self.needs_save = true;
        self.save_timer = Instant::now()
    }
    fn snapshot(&mut self) {
        if self.loaded && !self.eof && self.lib.can_remember(self.requested_at) {
            let key = self.path().to_owned();
            self.lib
                .progress(&key, self.mp.num("time-pos"), self.mp.num("duration"));
        }
    }
    pub fn shutdown(&mut self) {
        self.stop();
        self.save();
        let _ = self.mp.cmd(&["stop"]);
    }
    fn clear_ab(&mut self) {
        self.a = None;
        self.b = None;
        let _ = self.mp.set("ab-loop-b", "no");
        let _ = self.mp.set("ab-loop-a", "no");
    }
    fn stop(&mut self) {
        self.gaps = Default::default();
        self.snapshot();
        self.pixel_commands.clear();
        if self.readback_since.take().is_some() {
            let _ = self.restore_decoder();
        }
        if self.record {
            let _ = self.finish_recording();
        }
        self.loaded = false;
        self.pending = false;
        self.eof = false;
        self.info = false;
        self.media_info.clear();
        self.starting = None;
        self.initial_seek = None;
        self.notice.0.clear();
        self.error.clear();
        self.wanted = -1;
        self.dims = (0, 0);
        self.title.clear();
        self.is_audio = false;
        self.clear_ab();
    }
    fn play(&mut self, i: usize) -> Status {
        if i >= self.lib.current().items.len() {
            return Err("播放列表为空".into());
        }
        self.stop();
        self.mp.prepare_video()?;
        self.lib.list_mut(self.lib.playing).index = i;
        self.revision += 1;
        self.requested_at = Instant::now();
        self.pending = true;
        self.title = basename(self.path());
        // Prime the renderer before starting the audio clock, including on cold shader caches.
        self.starting = self.lib.auto_play.then(Instant::now);
        self.mp.set("pause", "yes")?;
        if self.mp.preparing {
            return Ok(());
        }
        self.load_ready()
    }
    fn load_ready(&mut self) -> Status {
        if let Err(e) = self.mp.cmd(&["loadfile", self.path(), "replace"]) {
            self.fail(e.clone());
            return Err(e);
        }
        self.wanted = self.mp.num("playlist/0/id") as i64;
        Ok(())
    }
    pub fn open_one(&mut self, path: String, at: Option<f64>, requested_at: Instant) -> Status {
        self.cancel_opens();
        self.replace(vec![path], 0)?;
        self.requested_at = requested_at;
        self.initial_seek = at;
        self.starting = Some(Instant::now());
        Ok(())
    }
    pub fn set_playing(&mut self, play: bool) -> Status {
        if self.pending || self.starting.is_some() {
            self.starting = play.then(Instant::now);
            return Ok(());
        }
        if play && self.eof {
            self.seek(0., true)?;
            self.eof = false;
        }
        if self.loaded {
            self.mp.set("pause", if play { "no" } else { "yes" })?;
        }
        Ok(())
    }
    fn replace(&mut self, v: Vec<String>, i: usize) -> Status {
        self.stop();
        self.lib.playing = 0;
        self.lib.select_list(0);
        self.lib.temporary = Playlist::default();
        self.lib.temporary.add(v);
        self.play(i)
    }
    fn move_next(&mut self, delta: isize, auto: bool) -> Status {
        if self.lib.current().items.is_empty() {
            return Err("请先打开文件".into());
        }
        let n = self.lib.current().items.len();
        if auto && self.end_action > 0 {
            self.eof = true;
            self.mp.set("pause", "yes")?;
            return Ok(());
        }
        let idx = match self.lib.mode {
            2 if auto => self.lib.current().index,
            3 if n > 1 => (self.lib.current().index + 1 + now() as usize % (n - 1)) % n,
            0 if auto && self.lib.current().index + 1 == n => {
                self.eof = true;
                return Ok(());
            }
            _ => (self.lib.current().index as isize + delta).rem_euclid(n as isize) as usize,
        };
        self.play(idx)
    }
    // Changing playback cancels pending opens, but an explicit addition to a
    // saved list must still complete without starting the old media.
    fn cancel_opens(&mut self) {
        self.imports.retain_mut(|job| {
            job.autoplay = false;
            job.append_to.is_some_and(|id| id != 0)
        });
    }
    fn open(&mut self, op: &str, paths: Vec<String>) -> Status {
        if paths.is_empty() {
            return Err("没有可播放的项目".into());
        }
        if paths.iter().all(|s| subtitle(s)) {
            for p in paths {
                self.mp.cmd(&["sub-add", &p, "select"])?
            }
            self.say("已加载外挂字幕");
            return Ok(());
        }
        let mut focus = String::new();
        let mut list = paths;
        if (op == "folder" || op == "open" && self.lib.auto_folder)
            && list.len() == 1
            && PathBuf::from(&list[0]).is_file()
            && supported(&list[0])
            && !matches!(ext(&list[0]).as_str(), "m3u" | "m3u8" | "pls" | "dpl")
        {
            focus = list[0].clone();
            list[0] = PathBuf::from(&focus)
                .parent()
                .unwrap()
                .to_string_lossy()
                .into_owned();
        }
        let append_to = (op == "append").then_some(self.lib.viewing);
        if append_to == Some(0) {
            self.lib.show_queue = true;
        }
        if append_to.is_none() {
            self.cancel_opens();
        }
        let order_batch = append_to.is_none()
            && list.len() > 1
            && list.iter().all(|p| {
                !matches!(ext(p).as_str(), "m3u" | "m3u8" | "dpl" | "pls")
                    && !PathBuf::from(p).is_dir()
            });
        let (tx, files) = mpsc::channel();
        std::thread::spawn(move || {
            let mut result = expand(&list);
            if order_batch {
                sort_series(&mut result);
            }
            let _ = tx.send(result);
        });
        self.imports.push_back(Import {
            requested_at: Instant::now(),
            files,
            append_to,
            autoplay: true,
            focus,
        });
        Ok(())
    }
    pub fn busy(&self) -> bool {
        self.pending
            || !self.imports.is_empty()
            || self.starting.is_some()
            || self.export.is_some()
            || self.readback_since.is_some()
            || (self.loaded && self.mp.status.seeking)
    }
    pub fn poll(&mut self) {
        while let Some(job) = self.imports.front() {
            let files = match job.files.try_recv() {
                Ok(files) => files,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
            };
            let job = self.imports.pop_front().unwrap();
            if files.is_empty() {
                self.say("未找到可播放的媒体");
            } else if let Some(id) = job.append_to {
                if !self.lib.has_list(id)
                    || self
                        .lib
                        .list_cleared
                        .get(&id)
                        .is_some_and(|t| job.requested_at <= *t)
                {
                    continue;
                }
                let start = job.autoplay
                    && self.lib.list(id).items.is_empty()
                    && !self.loaded
                    && !self.pending
                    && id == self.lib.viewing;
                self.lib.list_mut(id).add(files);
                self.lists_changed |= id != 0;
                self.revision += 1;
                if start {
                    self.lib.playing = id;
                    if let Err(e) = self.play(0) {
                        self.fail(e)
                    } else {
                        self.requested_at = job.requested_at;
                    }
                }
                self.say("已添加到列表");
                self.save();
            } else {
                let idx = files.iter().position(|s| s == &job.focus).unwrap_or(0);
                if let Err(e) = self.replace(files, idx) {
                    self.fail(e);
                } else {
                    self.requested_at = job.requested_at;
                }
            }
        }
        if let Some(rx) = &self.export
            && let Ok(msg) = rx.try_recv()
        {
            self.export = None;
            self.say(msg);
        }
        if self.sleep.is_some_and(|s| s <= Instant::now()) {
            self.sleep = None;
            let _ = self.mp.set("pause", "yes");
            self.say("定时暂停");
        }
        if self.pending && self.mp.preparing {
            match self.mp.finish_preparation(false) {
                Ok(false) => return,
                Ok(true) => {
                    let _ = self.load_ready();
                }
                Err(e) => self.fail(e),
            }
        }
        let mut ended = false;
        for ev in self.mp.events() {
            match ev {
                Playback::Start(n) => self.start = n,
                Playback::Loaded if self.pending && self.start == self.wanted => {
                    self.loaded = true;
                    self.pending = false;
                    if self.starting.is_some() {
                        self.starting = Some(Instant::now())
                    }
                    let key = self.path().to_owned();
                    self.lib
                        .touch(&key, self.requested_at, self.mp.num("duration"));
                    self.lists_changed |= self.lib.can_remember(self.requested_at);
                    self.dims = (
                        self.mp.num("width") as usize,
                        self.mp.num("height") as usize,
                    );
                    self.is_audio = self.dims.0 == 0;
                    if !self.is_audio {
                        self.mp.prime_frame()
                    }
                    if self.is_audio && !self.mp.get("media-title").is_empty() {
                        self.title = self.mp.get("media-title")
                    }
                    let pos = self
                        .lib
                        .positions_for_playback()
                        .get(&key)
                        .copied()
                        .unwrap_or_default();
                    if let Some(at) = self.initial_seek.take() {
                        if at > 0. && self.mp.num("duration") > at {
                            let _ = self.seek(at, true);
                        }
                    } else if self.lib.resume && pos >= 3. && self.mp.num("duration") > pos + 3. {
                        let _ = self.seek(pos, true);
                        self.say(format!("继续播放  {}", clock(pos)));
                    } else {
                        self.notice.0.clear();
                    }
                    let _ = self.eq();
                    self.revision += 1;
                }
                Playback::Error(id, e) if id == self.wanted => self.fail(format!("无法播放 · {e}")),
                Playback::Ended(id) if id == self.wanted && self.loaded => ended = true,
                _ => {}
            }
        }
        if self.loaded
            && self.starting.is_some_and(|s| {
                s.elapsed().as_secs() >= 2
                    || !self.mp.status.seeking
                        && (self.is_audio || self.mp.submitted() && self.mp.status.configured)
            })
        {
            self.starting = None;
            let _ = self.mp.set("pause", "no");
        }
        if self.loaded
            && !self.eof
            && (ended
                || self.mp.status.eof && self.mp.status.paused.get() && self.mp.yes("eof-reached"))
        {
            let key = self.path().to_owned();
            self.lib.playback_progress().remove(&key);
            self.lib.positions.remove(&key);
            self.eof = true;
            if self.record
                && let Err(e) = self.finish_recording()
            {
                self.say(e)
            }
            if let Err(e) = self.move_next(1, true) {
                self.fail(e)
            }
        }
        if let Some(started) = self.readback_since {
            self.poll_readback(started);
        }
        // An audio-only session must not retain the previous video's 4K texture pool.
        if !self.pending
            && ((!self.loaded && self.mp.yes("idle-active"))
                || (self.is_audio && !self.mp.yes("vo-configured") && self.mp.get("vid") == "no"))
        {
            self.mp.release_video();
        }
        self.check_gap();
        if self.loaded && self.save_timer.elapsed().as_secs() >= 10 && !self.mp.status.paused.get()
        {
            self.snapshot();
            self.save()
        }
    }
    fn check_gap(&mut self) {
        let s = &self.mp.status;
        if !self.lib.skip_gaps
            || !self.loaded
            || self.is_audio
            || self.record
            || self.eof
            || self.starting.is_some()
            || self.a.is_some()
            || self.b.is_some()
            || s.seeking
            || s.buffering
            || s.paused.get()
            || !s.muted.get()
        {
            self.gaps = Default::default();
            return;
        }
        let list = self.lib.current();
        if let Some(entry) = list.items.get(list.index)
            && let Some(next) = self
                .gaps
                .target(s.time, s.duration, &entry.path, Instant::now())
            && self.mp.yes("mute")
            && !self.mp.yes("pause")
            && !self.mp.yes("seeking")
            && (self.mp.num("time-pos") - s.time).abs() < 0.01
        {
            // One exact seek per confirmed gap. A failed seek must not loop.
            let _ = self.mp.cmd(&["seek", &next.to_string(), "absolute+exact"]);
        }
    }
    fn fail(&mut self, msg: String) {
        self.starting = None;
        self.loaded = false;
        self.pending = false;
        self.error = msg.clone();
        self.last_error = msg;
        self.revision += 1;
    }
    // Scope automatic cover to fullscreen tiles. Keep the user's fit setting
    // with the decoder so moving it to another window also restores it.
    pub fn fullscreen_tile(&mut self, fill: bool) {
        match (fill, self.window_panscan) {
            (true, None) => {
                let before = self.mp.num("panscan");
                if self.mp.set("panscan", 1).is_ok() {
                    self.window_panscan = Some(before);
                }
            }
            (false, Some(before)) => {
                if self.mp.set("panscan", before).is_ok() {
                    self.window_panscan = None;
                }
            }
            _ => {}
        }
    }
    pub fn state(&mut self) -> Value {
        self.poll();
        let m = &self.mp;
        let duration = if self.loaded { m.status.duration } else { 0. };
        let t = if self.eof {
            duration
        } else if self.loaded {
            m.status.time
        } else {
            0.
        };
        let paused = !self.loaded || m.status.paused.get();
        self.paused = paused;
        let mut detail = String::new();
        if self.info && self.loaded {
            detail = self.details()
        }
        let msg = if self.notice.1.elapsed().as_millis() < 2200 {
            &self.notice.0
        } else {
            ""
        };
        let phase = if self.pending {
            "loading"
        } else if !self.error.is_empty() {
            "failed"
        } else if !self.loaded {
            "empty"
        } else if self.is_audio {
            "music"
        } else {
            "video"
        };
        json!({"title":self.title,"phase":phase,"error":self.error,"notice":msg,"pause":paused,"volume":self.lib.volume,"mute":m.status.muted.get(),
        "time":t,"duration":duration,"elapsed":clock(t),"total":clock(duration),"speed":self.lib.speed,"mode":self.lib.mode,"revision":self.revision,
        "active":self.lib.current().index,"count":self.lib.current().items.len(),
        "viewing":self.lib.viewing,"playing_list":self.lib.playing,
        "recent_view":self.lib.is_recent(),"list_count":self.lib.sidebar_count(),"list_title":self.lib.sidebar_title(),"list_index":if self.lib.is_recent(){0}else{self.lib.viewed().index},
        "sort":self.lib.viewed().order,"descending":self.lib.viewed().descending,"a":self.a,"b":self.b,"detail":detail,"exporting":self.export.is_some(),"record":self.record,
        "buffering":self.loaded&&m.status.buffering,"hide":self.lib.hide_bar,"end":if self.eof{self.end_action}else{0},"dim":self.dims,"display":m.status.display_size(),
        "cache":if self.loaded{m.status.cache}else{0.}})
    }
    pub fn details(&self) -> String {
        let m = &self.mp;
        format!(
            "{}  ×  {}    {:.2} fps     {}  ·  {}\n视频  {}   {}   {}   丢帧 {:.0}\n音频  {}   {} Hz   {}   {:.0} kb/s\n字幕  {}   缓冲 {:.1} s     {}",
            self.dims.0,
            self.dims.1,
            m.num("container-fps"),
            m.get("file-format"),
            m.get("video-format"),
            m.get("video-params/pixelformat"),
            m.get("video-params/gamma"),
            m.get("hwdec-current"),
            m.num("frame-drop-count"),
            m.get("audio-codec-name"),
            m.get("audio-params/samplerate"),
            m.get("audio-params/hr-channels"),
            m.num("audio-bitrate") / 1000.,
            m.get("sid"),
            m.num("demuxer-cache-duration"),
            m.get("mpv-version")
        )
    }
    fn seek(&mut self, x: f64, absolute: bool) -> Status {
        self.gaps = Default::default();
        if !self.loaded {
            return Err("当前没有正在播放的媒体".into());
        }
        self.mp.cmd(&[
            "seek",
            &x.to_string(),
            if absolute {
                "absolute+exact"
            } else {
                "relative+exact"
            },
        ])?;
        self.eof = false;
        Ok(())
    }
    fn eq(&self) -> Status {
        if self.mp.get("af").contains("xplayer_eq") {
            let _ = self.mp.cmd(&["af", "remove", "@xplayer_eq"]);
        }
        if self.lib.eq.iter().all(|v| *v == 0.) {
            return Ok(());
        }
        let bands = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
        let chain = bands
            .iter()
            .zip(self.lib.eq)
            .filter(|(_, v)| *v != 0.)
            .map(|(hz, g)| format!("equalizer=f={hz}:t=o:w=1:g={g}"))
            .collect::<Vec<_>>()
            .join(",");
        self.mp
            .cmd(&["af", "add", &format!("@xplayer_eq:lavfi=[{chain}]")])
    }
    // Direct VideoToolbox surfaces cannot be read by libmpv's PNG writer or CPU filters.
    // Wait for a CPU-readable frame without blocking the GPUI thread or its render callback.
    fn restore_decoder(&self) -> Status {
        let mode = decoder(self.lib.hardware, !self.mp.get("vf").is_empty());
        if self.mp.get("hwdec") != mode {
            self.mp.set("hwdec", mode)?;
        }
        Ok(())
    }
    fn poll_readback(&mut self, started: Instant) {
        if !self.pixel_commands.is_empty() {
            let fmt = self.mp.get("video-params/pixelformat");
            if !self.mp.yes("seeking") && !fmt.is_empty() && fmt != "videotoolbox" {
                for command in std::mem::take(&mut self.pixel_commands) {
                    if let Err(e) = self.act(&command, "") {
                        self.last_error = e.clone();
                        self.say(e);
                    }
                }
            } else if started.elapsed().as_secs() >= 3 {
                self.pixel_commands.clear();
                self.last_error = "读取视频帧超时".into();
                self.say(self.last_error.clone());
            }
        }
        // Keep consecutive captures on the same decoder. A video filter pins copy mode.
        if self.pixel_commands.is_empty() && started.elapsed().as_millis() >= 600 {
            self.readback_since = None;
            if let Err(e) = self.restore_decoder() {
                self.say(e)
            }
        }
    }
    fn filter(&mut self, kind: &str, name: &str, spec: &str) -> Status {
        let tag = format!("@xplayer_{name}");
        if self.filters.contains(name) {
            self.mp.cmd(&[kind, "remove", &tag])?;
            self.filters.remove(name);
        } else {
            self.mp.cmd(&[kind, "add", &format!("{tag}:{spec}")])?;
            self.filters.insert(name.into());
        }
        Ok(())
    }
    fn target(&self, ext: &str) -> Result<PathBuf, String> {
        let dir = self.lib.capture_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = basename(self.path())
            .chars()
            .map(|c| {
                if matches!(c, '/' | ':' | '\\') {
                    '_'
                } else {
                    c
                }
            })
            .take(46)
            .collect::<String>();
        Ok(dir.join(format!("{stem}-{}.{ext}", now())))
    }
    fn finish_recording(&mut self) -> Status {
        self.record = false;
        if let Some(start) = self.record_start.take() {
            let end = self.mp.num(if self.eof { "duration" } else { "time-pos" });
            if end < start + 0.1 {
                return Err("录制时间过短或发生了反向跳转".into());
            }
            self.export("mkv", Some((start, end)))?;
        } else {
            self.mp.set("stream-record", "")?;
            self.say("录制完成");
        }
        Ok(())
    }
    fn export(&mut self, kind: &str, range: Option<(f64, f64)>) -> Status {
        if self.record_start.is_some() {
            return Err("请先结束录制".into());
        }
        if self.export.is_some() {
            return Err("已有导出任务进行中".into());
        }
        if !self.loaded || remote(self.path()) {
            return Err("导出需要本地文件".into());
        }
        let mut args: Vec<String> = vec![
            "-nostdin".into(),
            "-loglevel".into(),
            "error".into(),
            "-n".into(),
        ];
        let out = self.target(kind)?;
        let input = self.path().to_owned();
        if kind == "jpg" {
            let step = (self.mp.num("duration") / 16.).max(0.05);
            args.extend([
                "-i".into(),
                input,
                "-vf".into(),
                format!("fps=1/{step},scale=320:-2,tile=4x4:padding=4:margin=4"),
                "-frames:v".into(),
                "1".into(),
            ]);
        } else {
            let Some((a, b)) = range.or(self.a.zip(self.b)) else {
                return Err("请先用 [ 和 ] 设置区间".into());
            };
            args.extend([
                "-ss".into(),
                a.to_string(),
                "-i".into(),
                input,
                "-t".into(),
                (b - a).to_string(),
            ]);
            // mpv uses one-based track numbers. ffmpeg maps per-type stream indices from zero.
            let audio = self.mp.num("aid").max(1.) as usize - 1;
            let video = self.mp.num("vid").max(1.) as usize - 1;
            let amap = format!("0:a:{audio}?");
            let vmap = format!("0:v:{video}?");
            args.extend(["-map_chapters".into(), "-1".into()]);
            let options = match kind {
                "gif" => vec![
                    "-map",
                    &vmap,
                    "-an",
                    "-vf",
                    "fps=12,scale=640:-2:flags=lanczos",
                ],
                "m4a" => vec!["-map", &amap, "-vn", "-c:a", "aac", "-b:a", "192k"],
                _ => vec![
                    "-map", &vmap, "-map", &amap, "-c:v", "libx264", "-preset", "veryfast", "-crf",
                    "18", "-pix_fmt", "yuv420p", "-c:a", "aac",
                ],
            };
            args.extend(options.into_iter().map(str::to_owned))
        }
        let tool = crate::preview::ffmpeg();
        let mut child = std::process::Command::new(tool)
            .env_remove("MallocSpaceEfficient")
            .args(&args)
            .arg(&out)
            .spawn()
            .map_err(|_| "导出需要安装 FFmpeg")?;
        let (tx, rx) = mpsc::channel();
        self.export = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(if child.wait().is_ok_and(|r| r.success()) {
                format!("已导出 · {}", out.file_name().unwrap().to_string_lossy())
            } else {
                "导出失败 · 请检查区间及音视频轨道".into()
            });
        });
        self.say("正在导出…");
        Ok(())
    }

    fn play_viewed(&mut self, index: usize) -> Status {
        if index >= self.lib.viewed().items.len() {
            return Err("播放列表为空".into());
        }
        if self.lib.viewing != self.lib.playing {
            self.stop();
            self.lib.playing = self.lib.viewing;
        }
        self.play(index)
    }
    fn edit_list(&mut self, op: &str, v: &str, n: usize) -> Status {
        let id = self.lib.viewing;
        let current = id == self.lib.playing;
        match op {
            "list-new" | "list-rename" | "list-copy" => {
                self.lib
                    .name_list(v, op != "list-rename", op == "list-copy")?
            }
            "list-switch" if v == "recent" => self.lib.select_list(0),
            "list-switch" => {
                let target = v.parse().map_err(|_| "列表已失效")?;
                if !self.lib.has_list(target) {
                    return Err("列表已失效".into());
                }
                self.lib.select_list(target);
                self.lib.show_queue = target == 0;
            }
            "recent-remove" if self.lib.is_recent() => self.lib.forget(v),
            "clear" if self.lib.is_recent() && v == "recent" => self.lib.clear_recent(),
            _ if self.lib.is_recent() => return Err("最近观看只支持移除记录或清空历史".into()),
            "list-delete" | "clear" => {
                if (op == "list-delete" && (id == 0 || v.is_empty()))
                    || (!v.is_empty() && v.parse::<u64>() != Ok(id))
                {
                    return Err("列表已变更".into());
                }
                if current && id != 0 {
                    if self.loaded || self.pending {
                        self.snapshot();
                        self.lib.detach_current(self.path().to_owned());
                    } else {
                        self.lib.playing = 0;
                    }
                } else if current {
                    self.stop();
                    m_stop(&self.mp)?;
                }
                if id != 0 {
                    self.lib.list_cleared.insert(id, Instant::now());
                }
                self.imports.retain(|job| {
                    job.append_to != Some(id) && (id != 0 || job.append_to.is_some())
                });
                if op == "list-delete" {
                    self.lib.playlists.retain(|p| p.id != id);
                    self.lib.list_cleared.remove(&id);
                    self.lib.select_list(0);
                } else {
                    let target = self.lib.list_mut(id);
                    target.items.clear();
                    target.positions.clear();
                    target.index = 0;
                }
            }
            "list-sort" => {
                let list = self.lib.list_mut(id);
                match v {
                    "episode" => list.order = Order::Episode,
                    "name" => list.order = Order::Name,
                    "added" => list.order = Order::Added,
                    "manual" => list.order = Order::Manual,
                    "reverse" => {
                        if list.order == Order::Manual {
                            list.items.reverse();
                            list.index = list.items.len().saturating_sub(1 + list.index);
                        } else {
                            list.descending = !list.descending;
                        }
                    }
                    _ => return Err("未知排序方式".into()),
                }
                list.sort();
            }
            "move" | "reorder" => {
                let (a, b) = v.split_once(',').ok_or("无效位置")?;
                let (a, b) = (
                    a.parse::<usize>().map_err(|_| "无效位置")?,
                    b.parse::<usize>().map_err(|_| "无效位置")?,
                );
                let list = self.lib.list_mut(id);
                if a >= list.items.len() || b >= list.items.len() {
                    return Err("无效位置".into());
                }
                if op == "reorder" {
                    list.move_row(a, b);
                } else {
                    list.items.swap(a, b);
                    if list.index == a {
                        list.index = b;
                    } else if list.index == b {
                        list.index = a;
                    }
                    list.order = Order::Manual;
                    list.descending = false;
                }
            }
            "remove" if n < self.lib.viewed().items.len() => {
                let active =
                    current && n == self.lib.current().index && (self.loaded || self.pending);
                if active && id != 0 {
                    self.snapshot();
                    self.lib.detach_current(self.path().to_owned());
                } else if active {
                    self.stop();
                    m_stop(&self.mp)?;
                }
                self.lib.list_mut(id).remove(n);
                if active && id == 0 && !self.lib.current().items.is_empty() {
                    self.play(self.lib.current().index)?;
                }
            }
            _ => return Err("无效列表项".into()),
        }
        Ok(())
    }
    pub fn act(&mut self, command: &str, arg: &str) -> Status {
        if (command.starts_with("shot:") || command.starts_with("filter:vf:"))
            && self.lib.hardware
            && self.loaded
            && !self.is_audio
            && (self.mp.get("video-params/pixelformat") == "videotoolbox"
                || !self.pixel_commands.is_empty())
        {
            if self.readback_since.is_none() {
                self.mp.set("hwdec", COPY)?;
                self.readback_since = Some(Instant::now());
            }
            self.pixel_commands.push(command.to_owned());
            return Ok(());
        }
        let (op, v) = command.split_once(':').unwrap_or((command, arg));
        let val = v
            .parse::<f64>()
            .ok()
            .filter(|s| s.is_finite())
            .unwrap_or(0.);
        let n = v.parse::<usize>().unwrap_or(usize::MAX);
        if matches!(op, "url" | "recent" | "favorite" | "restore") {
            self.cancel_opens();
        } else if op == "play" {
            self.imports.retain(|j| j.append_to.is_some());
        }
        let m = &self.mp;
        match op {
            "open" | "append" | "folder" => {
                self.open(op, serde_json::from_str(v).map_err(|_| "路径错误")?)?
            }
            "url" => {
                let s = v.trim();
                if !remote(s) {
                    return Err("请输入有效的网络地址".into());
                }
                self.replace(vec![s.into()], 0)?;
            }
            "recent" | "favorite" => {
                let Some(path) = (if op == "recent" {
                    &self.lib.recent
                } else {
                    &self.lib.favorites
                })
                .get(n)
                .cloned() else {
                    return Err("条目已失效".into());
                };
                self.replace(vec![path], 0)?;
            }
            "restore" if self.lib.playing != 0 && !self.lib.current().items.is_empty() => {
                self.lib.viewing = self.lib.playing;
                self.play(self.lib.current().index)?;
            }
            "restore" => {
                let files = self.lib.last.clone();
                if files.is_empty() {
                    return Err("没有历史列表".into());
                }
                let i = self.lib.index.min(files.len() - 1);
                self.replace(files, i)?;
            }
            "recent-clear" => {
                self.lib.clear_recent();
                self.lists_changed = true;
                self.revision += 1;
                self.save();
            }
            "history-clear" => {
                self.lib.clear_history();
                self.lists_changed = true;
                self.save();
                self.say("播放历史已清除");
            }
            "star" => {
                let p = self.path().to_owned();
                if p.is_empty() {
                    return Err("请先打开文件".into());
                }
                if self.lib.favorites.contains(&p) {
                    self.lib.favorites.retain(|x| *x != p);
                    self.say("已取消收藏")
                } else {
                    self.lib.favorites.push(p);
                    self.say("已收藏")
                }
            }
            "playlist-save" => {
                fs::write(v, playlist_text(&self.lib.sidebar_paths(), ext(v) == "dpl"))
                    .map_err(|e| e.to_string())?;
                self.say("列表已保存")
            }
            "play" if self.lib.is_recent() => return self.act("recent", v),
            "play" => self.play_viewed(n)?,
            "list-new" | "list-copy" | "list-rename" | "list-delete" | "list-switch"
            | "recent-remove" | "list-sort" | "move" | "reorder" | "remove" | "clear" => {
                self.edit_list(op, v, n)?;
                self.lists_changed |= op != "list-switch";
                self.revision += 1;
                self.save();
            }
            "video-error" => {
                self.stop();
                m_stop(&self.mp)?;
                self.fail("无法分配视频显示缓冲区，请缩小窗口后重试".into());
            }
            "stop" => {
                self.cancel_opens();
                self.stop();
                m_stop(&self.mp)?;
                self.revision += 1;
            }
            "pause" => {
                if self.starting.take().is_some() {
                    return Ok(());
                }
                if self.eof {
                    self.seek(0., true)?;
                    self.mp.set("pause", "no")?;
                } else if !self.loaded && !self.pending {
                    self.play_viewed(self.lib.viewed().index)?
                } else {
                    m.set("pause", if m.yes("pause") { "no" } else { "yes" })?
                }
            }
            "prev" => self.move_next(-1, false)?,
            "next" => self.move_next(1, false)?,
            "mode" => {
                self.lib.mode = if n < 4 {
                    n as u8
                } else {
                    (self.lib.mode + 1) % 4
                };
                self.say(MODES[self.lib.mode as usize]);
            }
            "seek" => self.seek(val, false)?,
            "jump" => self.seek(parse_time(v).ok_or("时间格式错误")?, true)?,
            "fraction" => self.seek(m.num("duration") * val.clamp(0., 1.), true)?,
            "step" => {
                m.cmd(&[if val < 0. {
                    "frame-back-step"
                } else {
                    "frame-step"
                }])?;
                self.eof = false;
            }
            "speed" | "speed-delta" => {
                if op == "speed" && val <= 0. {
                    return Err("请输入有效倍速".into());
                }
                let sp = if op == "speed" {
                    val
                } else {
                    self.lib.speed + val
                };
                let sp = (sp.clamp(0.1, 16.) * 100.).round() / 100.;
                m.set("speed", sp)?;
                self.lib.speed = sp;
                self.say(format!("速度  {sp:.2}×"))
            }
            "volume" | "gain" => {
                let vol = if op == "gain" {
                    self.lib.volume + val
                } else {
                    val
                };
                let vol = vol.round().clamp(0., 200.);
                m.set("volume", vol)?;
                m.set("mute", "no")?;
                self.automatic_mute = false;
                self.lib.volume = vol;
                if op == "gain" {
                    self.say(format!("音量  {vol:.0}%"))
                }
            }
            "mute" => {
                m.set("mute", if m.yes("mute") { "no" } else { "yes" })?;
                self.automatic_mute = false;
                self.say(if m.yes("mute") {
                    "静音"
                } else {
                    "已恢复声音"
                })
            }
            "chapter" => {
                m.cmd(&["add", "chapter", v])?;
            }
            "prop" | "delta" | "toggle" => {
                let (k, value) = v.split_once(':').unwrap_or((v, ""));
                let value = if value.is_empty() { arg } else { value };
                match op {
                    "prop" => m.set(k, value)?,
                    "toggle" => m.cmd(&["cycle", k])?,
                    _ => m.cmd(&["add", k, value])?,
                }
                if k == "sub-scale" {
                    self.lib.sub_size = m.num(k)
                }
                let result = m.get(k);
                self.say(format!("{}   {}", property(k), result));
            }
            "eq" => {
                let mut e = self.lib.eq;
                if !v.is_empty() {
                    if n < 10 {
                        e[n] = arg.parse::<f64>().unwrap_or_default().clamp(-12., 12.)
                    } else {
                        return Err("频段错误".into());
                    }
                } else {
                    e = [0.; 10]
                }
                self.lib.eq = e;
                self.eq()?;
            }
            "filter" => {
                let mut p = v.splitn(3, ':');
                let k = p.next().unwrap_or("");
                let name = p.next().unwrap_or("");
                let spec = p.next().unwrap_or("");
                self.filter(k, name, spec)?;
                if k == "vf" && self.readback_since.is_none() {
                    self.restore_decoder()?;
                }
            }
            "rotate" => {
                let r = (m.num("video-rotate") as i32 + val as i32).rem_euclid(360);
                m.set("video-rotate", r)?;
                self.say(format!("旋转  {r}°"))
            }
            "reset-color" => {
                for k in ["brightness", "contrast", "saturation", "hue", "gamma"] {
                    m.set(k, 0)?
                }
                self.say("已还原画面色彩");
            }
            "reset-view" => {
                for k in [
                    "video-zoom",
                    "video-pan-x",
                    "video-pan-y",
                    "video-rotate",
                    "panscan",
                ] {
                    m.set(k, 0)?
                }
                m.set("video-aspect-override", "no")?;
                m.set("video-crop", "")?;
                self.say("画面尺寸已还原");
            }
            "subtitle" | "audio" => {
                m.cmd(&[
                    if op == "subtitle" {
                        "sub-add"
                    } else {
                        "audio-add"
                    },
                    v,
                    "select",
                ])?;
                self.say("已载入外部轨道")
            }
            "ab-a" => {
                if !self.loaded {
                    return Err("请先播放媒体".into());
                }
                let t = m.num("time-pos");
                self.clear_ab();
                self.a = Some(t);
                self.say(format!("A  {}", clock(t)))
            }
            "ab-b" => {
                let a = self.a.ok_or("请先按 [ 标记起点")?;
                let t = m.num("time-pos");
                if t < a + 0.1 {
                    return Err("终点必须晚于起点".into());
                }
                m.set("ab-loop-a", a)?;
                m.set("ab-loop-b", t)?;
                self.b = Some(t);
                self.say(format!("循环  {} – {}", clock(a), clock(t)))
            }
            "ab-clear" => {
                self.clear_ab();
                self.say("区间循环已关闭")
            }
            "mark" => {
                if !self.loaded {
                    return Err("请先播放媒体".into());
                }
                let pos = m.num("time-pos");
                let key = self.path().to_string();
                let marks = self.lib.marks.entry(key).or_default();
                marks.retain(|x| (pos - x.pos).abs() > 0.25);
                marks.push(Marker {
                    pos,
                    label: v.to_string(),
                });
                marks.sort_by(|a, b| a.pos.total_cmp(&b.pos));
                self.revision += 1;
                self.say(format!("添加书签  {}", clock(pos)));
                self.save();
            }
            "unmark" => {
                let key = self.path().to_string();
                if let Some(list) = self.lib.marks.get_mut(&key) {
                    if n < list.len() {
                        list.remove(n);
                    } else {
                        list.clear()
                    }
                }
                self.revision += 1;
            }
            "shot" => {
                let file = self.target("png")?;
                m.cmd(&["screenshot-to-file", &file.to_string_lossy(), v])?;
                self.say("已保存 PNG 截图")
            }
            "record" => {
                if self.record {
                    self.finish_recording()?
                } else {
                    if !self.loaded {
                        return Err("请先播放媒体".into());
                    }
                    if self.export.is_some() {
                        return Err("请等待当前导出完成".into());
                    }
                    if remote(self.path()) {
                        m.set("stream-record", self.target("mkv")?.to_string_lossy())?;
                        self.say("开始保存媒体流");
                    } else {
                        self.record_start = Some(m.num("time-pos"));
                        self.say("已标记录制起点 · 停止时保存播放区间");
                    }
                    self.record = true;
                }
            }
            "export" => self.export(v, None)?,
            "info" => self.info = !self.info,
            "bindings-reset" => {
                self.lib.custom_keys.clear();
                self.save();
                self.say("已恢复默认快捷键")
            }
            "bind" => {
                let (dest, source) = arg.split_once('=').ok_or("格式示例  j=left")?;
                let key = dest.trim().to_lowercase();
                let action = source.trim().to_lowercase();
                if key.is_empty()
                    || ["cmd-q", "cmd-w", "cmd-h", "cmd-m", "esc"].contains(&key.as_str())
                {
                    return Err("请选择其他快捷键".into());
                }
                if action.is_empty() || key == action {
                    self.lib.custom_keys.remove(&key);
                } else if self.default_key(&action).is_empty() {
                    return Err("右侧需要填写已有的默认快捷键".into());
                } else {
                    self.lib.custom_keys.insert(key, action);
                }
                self.save();
                self.say("快捷键已保存");
            }
            "setting" => {
                let l = &mut self.lib;
                match v {
                    "resume" => {
                        l.resume = !l.resume;
                        if !l.resume {
                            l.clear_progress()
                        }
                    }
                    "remember" => {
                        l.remember = !l.remember;
                        self.lists_changed = true;
                        if !l.remember {
                            l.clear_history()
                        }
                    }
                    "hw" => {
                        let hardware = !l.hardware;
                        m.set(
                            "hwdec",
                            decoder(
                                hardware,
                                self.readback_since.is_some() || !m.get("vf").is_empty(),
                            ),
                        )?;
                        l.hardware = hardware;
                    }
                    "auto" => l.auto_folder = !l.auto_folder,
                    "play" => l.auto_play = !l.auto_play,
                    "hide" => l.hide_bar = !l.hide_bar,
                    "gaps" => l.skip_gaps = !l.skip_gaps,
                    "capture" => l.capture = arg.into(),
                    "interval" => {
                        l.interval = arg
                            .parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite() && *n > 0.)
                            .ok_or("请输入秒数")?
                            .clamp(0.1, 3600.)
                    }
                    "slang" => {
                        m.set("slang", arg)?;
                        l.sub_lang = arg.into()
                    }
                    "alang" => {
                        m.set("alang", arg)?;
                        l.audio_lang = arg.into()
                    }
                    _ => return Err("未知设置".into()),
                }
                self.save()
            }
            "sleep" => {
                self.sleep = if n > 0 && n <= 1440 {
                    Some(Instant::now() + std::time::Duration::from_secs(n as u64 * 60))
                } else {
                    None
                };
                self.say(if self.sleep.is_some() {
                    format!("{n} 分钟后暂停")
                } else {
                    "定时暂停已取消".into()
                })
            }
            "end" => self.end_action = n.min(2) as u8,
            _ => return Err("此操作暂不可用".into()),
        }
        Ok(())
    }
}
fn m_stop(mp: &Mpv) -> Status {
    mp.cmd(&["stop"])
}
pub fn property(k: &str) -> &str {
    match k {
        "brightness" => "亮度",
        "contrast" => "对比度",
        "saturation" => "饱和度",
        "gamma" => "伽马",
        "hue" => "色相",
        "sub-delay" => "字幕延迟 (s)",
        "audio-delay" => "音频延迟 (s)",
        "sub-pos" => "字幕位置",
        "sub-scale" => "字幕缩放",
        "video-zoom" => "画面缩放",
        "sid" => "字幕轨道",
        "aid" => "音轨",
        "chapter" => "章节",
        "sub-visibility" => "显示字幕",
        "secondary-sid" => "第二字幕",
        "video-aspect-override" => "宽高比",
        "video-rotate" => "旋转",
        "panscan" => "铺满",
        "deinterlace" => "反交错",
        "video-crop" => "裁剪",
        _ => k,
    }
}

#[test]
fn decoder_policy_preserves_explicit_software_setting() {
    assert_eq!(decoder(false, false), "no");
    assert_eq!(decoder(false, true), "no");
    assert_eq!(decoder(true, false), DIRECT);
    assert_eq!(decoder(true, true), COPY);
}
