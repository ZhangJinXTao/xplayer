mod gaps;
mod library;
mod menu;
mod mpv;
mod player;
mod playlist;
mod session;

use player::Player;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char};

// Player access stays on the GPUI main thread. The frame callback only signals AppKit.
fn dispatch(p: &mut Player, cmd: &str, arg: &str) -> Value {
    match cmd {
        "settings" => return p.settings(),
        "menu" => return p.menu(arg),
        "key" => return json!(p.key(arg)),
        "probe" => {
            let mut info = p.state();
            for key in [
                "time-pos",
                "audio-codec-name",
                "current-ao",
                "audio-params/samplerate",
                "video-format",
                "video-params/pixelformat",
                "hwdec-current",
                "chapter",
                "chapters",
                "aid",
                "sid",
                "secondary-sid",
                "track-list/count",
                "sub-text",
                "sub-delay",
                "video-rotate",
                "brightness",
                "frame-drop-count",
                "estimated-frame-number",
                "sub-visibility",
                "audio-delay",
                "ab-loop-a",
                "ab-loop-b",
                "af",
                "vf",
                "video-crop",
                "video-aspect-override",
                "audio-out-params/channels",
                "vo-configured",
                "vid",
                "hwdec",
                "demuxer-cache-state/total-bytes",
            ] {
                info[key] = json!(p.mp.get(key))
            }
            info["last_error"] = json!(std::mem::take(&mut p.last_error));
            info["marks"] = json!(p.lib.marks.get(p.path()));
            info["recent"] = json!(p.lib.recent);
            info["entries"] = json!(p.lib.sidebar_paths());
            info["names"] = json!(p.lib.playlists.iter().map(|l| &l.name).collect::<Vec<_>>());
            return info;
        }
        _ => (),
    }
    let result = p.act(cmd, arg);
    match result {
        Ok(()) => json!({}),
        Err(e) => {
            p.last_error = e.clone();
            p.say(&e);
            json!({"error":e})
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer(id: u64, cmd: *const c_char, arg: *const c_char) -> *mut c_char {
    let cmd = unsafe { CStr::from_ptr(cmd) }.to_string_lossy();
    let arg = unsafe { CStr::from_ptr(arg) }.to_string_lossy();
    let value = if cmd == "post" {
        session::post(id, &arg, "");
        Value::Null
    } else if matches!(cmd.as_ref(), "add-panes" | "jump" | "speed") {
        session::post(id, &cmd, &arg);
        Value::Null
    } else if session::get(id).is_some_and(|s| s.player.try_borrow().is_ok()) {
        session::edit(id, |p| dispatch(p, &cmd, &arg))
    } else {
        Value::Null
    };
    CString::new(value.to_string()).unwrap().into_raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer_free(s: *mut c_char) {
    drop(unsafe { CString::from_raw(s) })
}
#[unsafe(no_mangle)]
extern "C" fn xplayer_claim_frame(id: u64, force: bool) -> *mut std::ffi::c_void {
    let Some(slot) = session::get(id) else {
        return std::ptr::null_mut();
    };
    let Ok(p) = slot.player.try_borrow() else {
        return std::ptr::null_mut();
    };
    p.mp.claim_frame(force)
}
#[unsafe(no_mangle)]
extern "C" fn xplayer_frame_submitted(id: u64, force: bool) {
    if let Some(slot) = session::get(id)
        && let Ok(p) = slot.player.try_borrow()
    {
        p.mp.frame_submitted();
        if p.paused && !force {
            session::post(id, "refresh", "");
        }
    }
}
fn main() {
    // Launch Services applies this before libmalloc starts. Direct execution
    // (including cargo run) bypasses Info.plist, so re-exec once in that case.
    // Honor an explicit setting, including "0" for a controlled comparison.
    if std::env::var_os("MallocSpaceEfficient").is_none()
        && let Ok(exe) = std::env::current_exe()
    {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .env("MallocSpaceEfficient", "1")
            .exec();
        eprintln!("Starting with system allocator defaults: {error}");
    }
    ui::run()
}

mod preview;
mod ui;

// Cocoa copies these bytes before returning to the main loop.
#[unsafe(no_mangle)]
unsafe extern "C" fn xplayer_thumbnail(id: u64, seconds: f64, len: *mut usize) -> *const u8 {
    unsafe {
        *len = 0;
    }
    let Some(s) = session::get(id) else {
        return std::ptr::null();
    };
    session::edit(id, |p| {
        let mut preview = s.preview.borrow_mut();
        let path = if p.loaded && !p.is_audio {
            p.path()
        } else {
            ""
        };
        let bytes = preview.poll(path, seconds);
        unsafe {
            *len = bytes.len();
        }
        bytes.as_ptr()
    })
}
