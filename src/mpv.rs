//! Renderer setup and teardown run with an exclusive GL context on serial
//! queues. Only the main thread presents frames and operates the player.
use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
type Handle = *mut c_void;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_DOUBLE: c_int = 5;
#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    tag: u64,
    data: Handle,
}
#[repr(C)]
struct Property {
    name: *const c_char,
    format: c_int,
    data: Handle,
}
// Poll the event queue once per UI update. Even simple synchronous property
// reads can wait for another video to finish configuring its decoder.
#[derive(Default)]
pub struct Status {
    pub time: f64,
    pub duration: f64,
    pub cache: f64,
    pub seeking: bool,
    pub configured: bool,
    pub buffering: bool,
    pub eof: bool,
    pub paused: Cell<bool>,
    pub muted: Cell<bool>,
    display: [f64; 2],
    rotation: i32,
}
const WATCH: [(&str, c_int); 12] = [
    ("video-out-params/rotate", MPV_FORMAT_DOUBLE),
    ("dwidth", MPV_FORMAT_DOUBLE),
    ("dheight", MPV_FORMAT_DOUBLE),
    ("time-pos", MPV_FORMAT_DOUBLE),
    ("duration", MPV_FORMAT_DOUBLE),
    ("demuxer-cache-duration", MPV_FORMAT_DOUBLE),
    ("seeking", MPV_FORMAT_FLAG),
    ("vo-configured", MPV_FORMAT_FLAG),
    ("paused-for-cache", MPV_FORMAT_FLAG),
    ("eof-reached", MPV_FORMAT_FLAG),
    ("pause", MPV_FORMAT_FLAG),
    ("mute", MPV_FORMAT_FLAG),
];
impl Status {
    pub fn display_size(&self) -> [f64; 2] {
        let [w, h] = self.display;
        // dwidth/dheight already include pixel aspect. mpv reports rotation
        // separately, combining container metadata and the user's rotation.
        if self.rotation.rem_euclid(180) == 90 {
            [h, w]
        } else {
            [w, h]
        }
    }
    unsafe fn update(&mut self, event: &Event) {
        let Some(&(name, format)) = WATCH.get(event.tag as usize) else {
            return;
        };
        // mpv owns both pointers until the next mpv_wait_event.
        let Some(prop) = (unsafe { event.data.cast::<Property>().as_ref() }) else {
            return;
        };
        let available = prop.format == format && !prop.data.is_null();
        if format == MPV_FORMAT_DOUBLE {
            let n = if available {
                unsafe { *prop.data.cast::<f64>() }
            } else {
                0.
            };
            let n = if n.is_finite() { n } else { 0. };
            match name {
                "video-out-params/rotate" => self.rotation = n as i32,
                "dwidth" => self.display[0] = n,
                "dheight" => self.display[1] = n,
                "time-pos" => self.time = n,
                "duration" => self.duration = n,
                _ => self.cache = n,
            }
        } else {
            let v = available && unsafe { *prop.data.cast::<c_int>() != 0 };
            match name {
                "seeking" => self.seeking = v,
                "vo-configured" => self.configured = v,
                "paused-for-cache" => self.buffering = v,
                "eof-reached" => self.eof = v,
                "mute" => self.muted.set(v),
                "pause" => self.paused.set(v),
                _ => {}
            }
        }
    }
}
#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
    id: i64,
}
#[repr(C)]
struct Param {
    id: c_int,
    data: Handle,
}
#[repr(C)]
struct Init {
    resolve: unsafe extern "C" fn(Handle, *const c_char) -> Handle,
    context: Handle,
}
#[repr(C)]
struct Fbo {
    id: c_int,
    w: c_int,
    h: c_int,
    format: c_int,
}
unsafe extern "C" {
    fn xplayer_attach_video(id: u64, mp: Handle) -> bool;
    fn xplayer_take_renderer(id: u64, wait: bool, render: *mut Handle) -> c_int;
    fn xplayer_schedule_frame(id: u64);
    fn xplayer_current(id: u64);
    fn xplayer_release_video(id: u64);
    fn xplayer_retire(id: u64, job: Handle);
    fn mpv_create() -> Handle;
    fn mpv_initialize(h: Handle) -> c_int;
    fn mpv_set_option_string(h: Handle, n: *const c_char, v: *const c_char) -> c_int;
    fn mpv_get_property(h: Handle, name: *const c_char, format: c_int, out: Handle) -> c_int;
    fn mpv_get_property_string(h: Handle, n: *const c_char) -> *mut c_char;
    fn mpv_set_property_string(h: Handle, n: *const c_char, v: *const c_char) -> c_int;
    fn mpv_command(h: Handle, args: *const *const c_char) -> c_int;
    fn mpv_free(p: Handle);
    fn mpv_observe_property(h: Handle, tag: u64, name: *const c_char, format: c_int) -> c_int;
    fn mpv_wait_event(h: Handle, timeout: f64) -> *const Event;
    fn mpv_error_string(code: c_int) -> *const c_char;
    fn mpv_terminate_destroy(h: Handle);
    fn mpv_render_context_create(r: *mut Handle, h: Handle, args: *mut Param) -> c_int;
    fn mpv_render_context_set_update_callback(
        r: Handle,
        callback: Option<extern "C" fn(Handle)>,
        ctx: Handle,
    );
    fn mpv_render_context_update(r: Handle) -> u64;
    fn mpv_render_context_render(r: Handle, args: *mut Param) -> c_int;
    fn mpv_render_context_free(r: Handle);
    fn dlsym(h: Handle, name: *const c_char) -> Handle;
}
unsafe extern "C" fn gl_symbol(_: Handle, name: *const c_char) -> Handle {
    unsafe { dlsym((-2isize) as Handle, name) }
}
// libmpv calls back from decoder threads. The allocation stays put until the
// render callback is unregistered and the context has been destroyed.
struct Signal {
    id: u64,
    dirty: AtomicBool,
}
extern "C" fn update(ptr: Handle) {
    let signal = unsafe { &*ptr.cast::<Signal>() };
    if !signal.dirty.swap(true, Ordering::AcqRel) {
        unsafe { xplayer_schedule_frame(signal.id) }
    }
}
fn c(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}
fn check(i: c_int) -> Result<(), String> {
    if i < 0 {
        Err(unsafe { CStr::from_ptr(mpv_error_string(i)) }
            .to_string_lossy()
            .into_owned())
    } else {
        Ok(())
    }
}
pub enum Playback {
    Start(i64),
    Loaded,
    Error(i64, String),
    Ended(i64),
}
#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer_create_renderer(render: *mut Handle, h: Handle) -> c_int {
    let mut init = Init {
        resolve: gl_symbol,
        context: null_mut(),
    };
    let mut params = [
        Param {
            id: 1,
            data: c"opengl".as_ptr().cast_mut().cast(),
        },
        Param {
            id: 2,
            data: (&raw mut init).cast(),
        },
        Param {
            id: 0,
            data: null_mut(),
        },
    ];
    unsafe { mpv_render_context_create(render, h, params.as_mut_ptr()) }
}
pub struct Mpv {
    pub preparing: bool,
    pub status: Status,
    h: Handle,
    render: Handle,
    signal: Box<Signal>,
    submitted: std::cell::Cell<bool>,
}
impl Mpv {
    pub fn new(id: u64) -> Result<Self, String> {
        let h = unsafe { mpv_create() };
        if h.is_null() {
            return Err("无法创建 libmpv".into());
        }
        let mp = Self {
            preparing: false,
            status: Status::default(),
            h,
            render: null_mut(),
            submitted: std::cell::Cell::new(false),
            signal: Box::new(Signal {
                id,
                dirty: AtomicBool::new(false),
            }),
        };
        for (name, val) in [
            ("config", "no"),
            ("vo", "libmpv"),
            // GPUI owns these controls. Loading the CLI's Lua helpers would
            // create six extra threads and script clients per video.
            ("osc", "no"),
            ("load-scripts", "no"),
            ("load-stats-overlay", "no"),
            ("load-console", "no"),
            ("load-positioning", "no"),
            ("load-select", "no"),
            ("load-commands", "no"),
            ("load-context-menu", "no"),
            ("input-default-bindings", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("audio-pitch-correction", "yes"),
            ("volume-max", "200"),
            ("sub-auto", "fuzzy"),
            ("sub-font", "Hiragino Sans GB"),
            ("audio-file-auto", "exact"),
            ("osd-level", "1"),
            ("osd-font-size", "27"),
            ("screenshot-format", "png"),
            ("network-timeout", "12"),
            ("demuxer-max-bytes", "32MiB"),
            ("demuxer-max-back-bytes", "4MiB"),
            ("demuxer-readahead-secs", "0.5"),
            ("vd-lavc-threads", "4"),
            ("sub-codepage", "auto"),
            ("ytdl", "no"),
        ] {
            if let Err(e) =
                check(unsafe { mpv_set_option_string(h, c(name).as_ptr(), c(val).as_ptr()) })
            {
                eprintln!("mpv option {name}: {e}");
            }
        }
        if std::env::var_os("XPLAYER_NULL_AUDIO").is_some() {
            unsafe {
                mpv_set_option_string(h, c"ao".as_ptr(), c"null".as_ptr());
            }
        }
        if std::env::var_os("XPLAYER_DEBUG").is_some() {
            unsafe {
                mpv_set_option_string(h, c"terminal".as_ptr(), c"yes".as_ptr());
            }
        }
        check(unsafe { mpv_initialize(h) })?;
        for (tag, (name, format)) in WATCH.iter().enumerate() {
            check(unsafe { mpv_observe_property(h, tag as u64, c(name).as_ptr(), *format) })?;
        }
        Ok(mp)
    }
    pub fn retry_pending_frame(&self) {
        if self.signal.dirty.load(Ordering::Acquire) {
            unsafe { xplayer_schedule_frame(self.signal.id) }
        }
    }
    pub fn simulate_missed_frame(&self) {
        self.signal.dirty.store(true, Ordering::Release);
    }
    pub fn prime_frame(&self) {
        self.submitted.set(false);
        self.signal.dirty.store(true, Ordering::Release);
        self.retry_pending_frame();
    }
    pub fn submitted(&self) -> bool {
        self.submitted.get()
    }
    pub fn prepare_video(&mut self) -> Result<(), String> {
        if !self.render.is_null() || self.preparing {
            return Ok(());
        }
        self.preparing = unsafe { xplayer_attach_video(self.signal.id, self.h) };
        if !self.preparing {
            return Err("无法创建 OpenGL 视频层".into());
        }
        Ok(())
    }
    pub fn finish_preparation(&mut self, wait: bool) -> Result<bool, String> {
        if !self.preparing {
            return Ok(true);
        }
        let result = unsafe { xplayer_take_renderer(self.signal.id, wait, &mut self.render) };
        if result == 1 {
            return Ok(false);
        }
        self.preparing = false;
        check(result).inspect_err(|_| unsafe { xplayer_release_video(self.signal.id) })?;
        unsafe {
            mpv_render_context_set_update_callback(
                self.render,
                Some(update),
                (&raw mut *self.signal).cast(),
            );
        }
        Ok(true)
    }
    // Hand off exclusive ownership only after disabling every callback. Keep
    // the signal allocation alive until libmpv has released the renderer.
    pub fn retire(&mut self) {
        let _ = self.finish_preparation(true);
        if self.render.is_null() {
            return;
        }
        unsafe {
            xplayer_current(self.signal.id);
            mpv_render_context_set_update_callback(self.render, None, null_mut());
            let id = self.signal.id;
            let job = Box::new(Retired {
                h: std::mem::replace(&mut self.h, null_mut()),
                render: std::mem::replace(&mut self.render, null_mut()),
                _signal: std::mem::replace(
                    &mut self.signal,
                    Box::new(Signal {
                        id,
                        dirty: AtomicBool::new(false),
                    }),
                ),
            });
            xplayer_retire(id, Box::into_raw(job).cast());
        }
    }
    pub fn release_video(&mut self) {
        let _ = self.finish_preparation(true);
        if self.render.is_null() {
            return;
        }
        unsafe {
            xplayer_current(self.signal.id);
            mpv_render_context_set_update_callback(self.render, None, null_mut());
            mpv_render_context_free(self.render);
            self.render = null_mut();
            self.signal.dirty.store(false, Ordering::Release);
            xplayer_release_video(self.signal.id);
        }
    }
    // AppKit allows only one job per renderer, and joins it before teardown.
    // The job borrows the native handle only, never the session or its RefCell.
    pub fn claim_frame(&self, force: bool) -> Handle {
        if self.render.is_null() || !(self.signal.dirty.swap(false, Ordering::AcqRel) || force) {
            return null_mut();
        }
        self.render
    }
    pub fn frame_submitted(&self) {
        self.submitted.set(true);
    }
    pub fn cmd(&self, args: &[&str]) -> Result<(), String> {
        let parts: Vec<_> = args.iter().map(|x| c(x)).collect();
        let mut pp: Vec<_> = parts.iter().map(|x| x.as_ptr()).collect();
        pp.push(null());
        check(unsafe { mpv_command(self.h, pp.as_ptr()) })
    }
    pub fn get(&self, k: &str) -> String {
        unsafe {
            let p = mpv_get_property_string(self.h, c(k).as_ptr());
            if p.is_null() {
                return String::new();
            }
            let v = CStr::from_ptr(p).to_string_lossy().into_owned();
            mpv_free(p.cast());
            v
        }
    }
    pub fn num(&self, k: &str) -> f64 {
        // Track selectors may be a numeric id or the strings "no" / "auto".
        if matches!(k, "aid" | "vid" | "sid") {
            return self.get(k).parse::<u32>().unwrap_or_default() as f64;
        }
        let mut n = 0.0f64;
        let rc = unsafe {
            mpv_get_property(
                self.h,
                c(k).as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&raw mut n).cast(),
            )
        };
        if rc >= 0 && n.is_finite() { n } else { 0. }
    }
    pub fn yes(&self, k: &str) -> bool {
        let mut flag = 0i32;
        unsafe {
            mpv_get_property(
                self.h,
                c(k).as_ptr(),
                MPV_FORMAT_FLAG,
                (&raw mut flag).cast(),
            ) >= 0
                && flag != 0
        }
    }
    pub fn set(&self, k: &str, v: impl ToString) -> Result<(), String> {
        let value = v.to_string();
        check(unsafe { mpv_set_property_string(self.h, c(k).as_ptr(), c(&value).as_ptr()) })?;
        if k == "pause" {
            self.status.paused.set(value == "yes")
        }
        if k == "mute" {
            self.status.muted.set(value == "yes")
        }
        Ok(())
    }
    pub fn events(&mut self) -> Vec<Playback> {
        let mut out = vec![];
        unsafe {
            loop {
                let e = &*mpv_wait_event(self.h, 0.);
                match e.id {
                    0 => break,
                    6 if !e.data.is_null() => out.push(Playback::Start(*e.data.cast::<i64>())),
                    // FILE_LOADED fires while dimension reads can still block.
                    // PLAYBACK_RESTART fires after the first frame is ready (also
                    // for paused loads). Player ignores subsequent seek restarts.
                    21 => out.push(Playback::Loaded),
                    22 => self.status.update(e),
                    7 if !e.data.is_null() => {
                        let end = &*e.data.cast::<EndFile>();
                        match end.reason {
                            0 => out.push(Playback::Ended(end.id)),
                            4 => out.push(Playback::Error(
                                end.id,
                                check(end.error).err().unwrap_or_else(|| "打开失败".into()),
                            )),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}
// No session access here. The calling queue exclusively owns this renderer
// and the current GL context until the draw and flush finish.
#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer_render_frame(renderer: Handle, w: i32, h: i32, fbo: i32) -> bool {
    let mut target = Fbo {
        id: fbo,
        w,
        h,
        format: 0x8058, // GL_RGBA8
    };
    // The first IOSurface row is the top of the presented image.
    let mut flip = 0i32;
    let mut block = 0i32;
    let mut p = [
        Param {
            id: 3,
            data: (&raw mut target).cast(),
        },
        Param {
            id: 4,
            data: (&raw mut flip).cast(),
        },
        Param {
            id: 12,
            data: (&raw mut block).cast(),
        },
        Param {
            id: 0,
            data: null_mut(),
        },
    ];
    unsafe {
        mpv_render_context_update(renderer);
        mpv_render_context_render(renderer, p.as_mut_ptr()) >= 0
    }
}
struct Retired {
    h: Handle,
    render: Handle,
    _signal: Box<Signal>,
}
#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer_destroy_retired(ptr: Handle) {
    // Called once by xplayer_retire, with this renderer's context current.
    let job = unsafe { Box::from_raw(ptr.cast::<Retired>()) };
    unsafe {
        mpv_render_context_free(job.render);
        mpv_terminate_destroy(job.h);
    }
}
impl Drop for Mpv {
    fn drop(&mut self) {
        if self.h.is_null() {
            return;
        }
        self.release_video();
        unsafe {
            mpv_terminate_destroy(self.h);
        }
    }
}
