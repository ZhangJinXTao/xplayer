use std::{
    path::PathBuf,
    process::Command,
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::{Duration, Instant},
};

pub fn ffmpeg() -> PathBuf {
    let bundled = std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name("ffmpeg"))
        .unwrap_or_default();
    [
        bundled,
        PathBuf::from("/opt/homebrew/bin/ffmpeg"),
        PathBuf::from("/usr/local/bin/ffmpeg"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .unwrap_or_else(|| "ffmpeg".into())
}

// At most one decoder is active. Discard late results after a seek or file switch.
type Job = (String, u64);
#[derive(Default)]
pub struct Preview {
    requested: Option<(Job, Instant)>,
    active: Option<(Job, Receiver<Vec<u8>>)>,
    ready: Option<Job>,
    pixels: Vec<u8>,
}
impl Preview {
    pub fn poll(&mut self, path: &str, seconds: f64) -> &[u8] {
        if path.is_empty() || !path.starts_with('/') || seconds < 0. {
            self.requested = None;
            return &[];
        }
        let job = (path.to_owned(), (seconds * 4.).floor() as u64);
        if self.ready.as_ref() == Some(&job) {
            return &self.pixels;
        }
        if self.requested.as_ref().is_none_or(|(k, _)| k != &job) {
            self.requested = Some((job.clone(), Instant::now()));
        }
        if let Some((old, rx)) = &self.active {
            match rx.try_recv() {
                Ok(bytes) if old == &job => {
                    self.pixels = bytes;
                    self.ready = Some(job);
                    self.active = None;
                    return &self.pixels;
                }
                Err(TryRecvError::Empty) => return &[],
                _ => self.active = None,
            }
        }
        if self
            .requested
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() > Duration::from_millis(110))
        {
            let (tx, rx) = channel();
            self.active = Some((job.clone(), rx));
            std::thread::spawn(move || {
                let at = (job.1 as f64 / 4.).to_string();
                let filter = concat!(
                    "scale=192:108:force_original_aspect_ratio=decrease,",
                    "pad=192:108:(ow-iw)/2:(oh-ih)/2"
                );
                let data = Command::new(ffmpeg())
                    .env_remove("MallocSpaceEfficient")
                    .args([
                        "-nostdin", "-v", "error", "-ss", &at, "-threads", "2", "-i", &job.0,
                    ])
                    .args(["-frames:v", "1", "-an", "-sn", "-vf", filter])
                    .args(["-c:v", "mjpeg", "-threads", "1", "-f", "image2pipe", "-"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| o.stdout)
                    .unwrap_or_default();
                let _ = tx.send(data);
            });
        }
        &[]
    }
}

pub fn cover(path: &str) -> Option<Vec<u8>> {
    // No network requests or playlist expansion when browsing history.
    if !matches!(
        crate::library::ext(path).as_str(),
        "mp4"
            | "mov"
            | "mkv"
            | "webm"
            | "m4v"
            | "ts"
            | "avi"
            | "flv"
            | "wmv"
            | "mpg"
            | "mpeg"
            | "m2ts"
    ) || !std::path::Path::new(path).is_file()
    {
        return None;
    }
    static DECODE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = DECODE.lock().ok()?;
    let res = Command::new(ffmpeg())
        .env_remove("MallocSpaceEfficient")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-threads",
            "1",
            "-i",
            path,
            "-frames:v",
            "1",
            "-an",
            "-sn",
            "-filter_threads",
            "1",
            "-vf",
            "scale=144:82:force_original_aspect_ratio=increase,crop=144:82",
            "-c:v",
            "mjpeg",
            "-threads",
            "1",
            "-f",
            "image2pipe",
            "-",
        ])
        .output()
        .ok()?;
    (res.status.success() && !res.stdout.is_empty()).then_some(res.stdout)
}
