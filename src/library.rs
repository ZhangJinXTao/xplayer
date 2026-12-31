use crate::playlist::{Playlist, episode_key};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
pub const MEDIA: &str = "mp4 mkv mov avi m4v mpeg mpg ts mts m2ts webm flv wmv asf 3gp 3g2 vob ogv divx xvid rm rmvb f4v mxf iso mp3 flac wav aac ogg oga m4a mka opus wma aiff aif ape ac3 dts alac dsf dff caf mp2 m4b wavpack wv amr mid hevc h264 h265 av1 ivf m3u m3u8 pls dpl";
pub fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub fn supported(p: &str) -> bool {
    let e = ext(p);
    MEDIA.split_whitespace().any(|x| x == e)
}
pub fn subtitle(p: &str) -> bool {
    matches!(
        ext(p).as_str(),
        "srt" | "ass" | "ssa" | "vtt" | "sub" | "idx" | "smi" | "sup" | "lrc" | "scc" | "ttml"
    )
}
pub fn remote(p: &str) -> bool {
    p.split_once("://").is_some_and(|(protocol, rest)| {
        !rest.is_empty()
            && matches!(
                protocol,
                "http"
                    | "https"
                    | "rtsp"
                    | "rtmp"
                    | "rtmps"
                    | "srt"
                    | "udp"
                    | "rtp"
                    | "tcp"
                    | "ftp"
                    | "smb"
                    | "dvd"
                    | "bd"
                    | "bluray"
            )
    })
}
pub fn basename(p: &str) -> String {
    let name = if remote(p) {
        p.split(['?', '#']).next().unwrap_or(p)
    } else {
        p
    };
    name.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .to_owned()
}
pub fn clock(t: f64) -> String {
    let n = t.max(0.) as u64;
    if n >= 3600 {
        format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{:02}:{:02}", n / 60, n % 60)
    }
}
pub fn parse_time(s: &str) -> Option<f64> {
    let parts: Vec<_> = s.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut n = 0.;
    for (i, p) in parts.iter().enumerate() {
        let v = p.parse::<f64>().ok()?;
        if !v.is_finite() || v < 0. || i > 0 && v >= 60. || i + 1 < parts.len() && v.fract() != 0. {
            return None;
        }
        n = n * 60. + v;
    }
    (n <= 1e10).then_some(n)
}
fn natural(path: &Path) -> String {
    episode_key(&path.file_name().unwrap_or_default().to_string_lossy())
}
pub fn expand(sources: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut files = vec![];
    for src in sources {
        collect(src, &mut seen, &mut files, 0);
    }
    files
}
fn collect(s: &str, seen: &mut HashSet<PathBuf>, out: &mut Vec<String>, depth: u8) {
    if depth > 16 || out.len() >= 20000 || s.contains(['\n', '\r', '\0']) {
        return;
    }
    if remote(s) {
        out.push(s.into());
        return;
    }
    let path = Path::new(s);
    if !path.is_absolute() {
        return;
    }
    let e = ext(s);
    if path.is_dir() {
        if !seen.insert(path.canonicalize().unwrap_or_else(|_| path.to_owned())) {
            return;
        }
        let mut entries: Vec<_> = fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|v| {
                !v.file_name().to_string_lossy().starts_with('.')
                    && v.file_type().is_ok_and(|t| !t.is_symlink())
            })
            .map(|v| v.path())
            .collect();
        entries.sort_by_cached_key(|v| natural(v));
        for p in entries {
            let item = p.to_string_lossy();
            if p.is_dir() || supported(&item) {
                collect(&item, seen, out, depth + 1)
            }
        }
    } else if matches!(e.as_str(), "m3u" | "m3u8" | "pls" | "dpl") {
        if !seen.insert(path.canonicalize().unwrap_or_else(|_| path.to_owned()))
            || !fs::metadata(s).is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
        {
            return;
        }
        let Ok(body) = fs::read_to_string(path) else {
            return;
        };
        if body.contains("#EXT-X-") {
            out.push(s.into());
            return;
        }
        let parent = path.parent().unwrap_or(Path::new("/"));
        for line in body.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let v = match e.as_str() {
                "dpl" => line.split_once("*file*").map(|x| x.1),
                "pls" => line
                    .split_once('=')
                    .filter(|x| x.0.to_lowercase().starts_with("file"))
                    .map(|x| x.1),
                _ => Some(line),
            };
            if let Some(v) = v.filter(|x| !x.is_empty()) {
                if remote(v) {
                    collect(v, seen, out, depth + 1)
                } else if !v.contains("://") {
                    let p = parent.join(v.replace('\\', "/"));
                    if p.is_file() && supported(&p.to_string_lossy()) {
                        collect(&p.to_string_lossy(), seen, out, depth + 1)
                    }
                }
            }
        }
    } else if !subtitle(s) && path.is_file() {
        out.push(s.into())
    }
}
pub fn playlist_text(files: &[String], dpl: bool) -> String {
    let mut body = String::from(if dpl { "DAUMPLAYLIST\n" } else { "#EXTM3U\n" });
    for (i, f) in files.iter().enumerate() {
        if dpl {
            body.push_str(&format!("{}*file*", i + 1))
        }
        body.push_str(f);
        body.push('\n');
    }
    body
}
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Marker {
    pub pos: f64,
    pub label: String,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub recent: Vec<String>,
    pub watched: BTreeMap<String, (u64, f64)>,
    #[serde(skip)]
    pub show_queue: bool,
    #[serde(skip)]
    pub recent_cleared: Option<std::time::Instant>,
    #[serde(skip)]
    pub list_cleared: BTreeMap<u64, std::time::Instant>,
    pub position_order: Vec<String>,
    #[serde(skip)]
    pub opened: BTreeMap<String, std::time::Instant>,
    #[serde(skip)]
    pub cleared_at: Option<std::time::Instant>,
    pub positions: BTreeMap<String, f64>,
    pub marks: BTreeMap<String, Vec<Marker>>,
    pub favorites: Vec<String>,
    pub volume: f64,
    pub speed: f64,
    pub mode: u8,
    pub resume: bool,
    pub hardware: bool,
    pub auto_folder: bool,
    pub remember: bool,
    pub interval: f64,
    pub sub_size: f64,
    pub last: Vec<String>,
    #[serde(skip)]
    pub temporary: Playlist,
    pub playlists: Vec<Playlist>,
    pub next_list: u64,
    pub viewing: u64,
    pub playing: u64,
    pub index: usize,
    pub sub_lang: String,
    pub audio_lang: String,
    pub eq: [f64; 10],
    pub hide_bar: bool,
    pub skip_gaps: bool,
    pub auto_play: bool,
    pub capture: String,
    pub custom_keys: BTreeMap<String, String>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            recent: vec![],
            watched: Default::default(),
            show_queue: false,
            recent_cleared: None,
            list_cleared: Default::default(),
            position_order: vec![],
            opened: BTreeMap::new(),
            cleared_at: None,
            positions: BTreeMap::new(),
            marks: BTreeMap::new(),
            favorites: vec![],
            volume: 70.,
            speed: 1.,
            mode: 0,
            resume: true,
            hardware: true,
            auto_folder: false,
            remember: true,
            interval: 5.,
            sub_size: 1.,
            last: vec![],
            temporary: Playlist::default(),
            playlists: Vec::new(),
            next_list: 1,
            playing: 0,
            viewing: 0,
            index: 0,
            sub_lang: "zh,chi,zho,chs,zh-Hans,en".into(),
            audio_lang: String::new(),
            eq: [0.; 10],
            hide_bar: true,
            skip_gaps: false,
            auto_play: true,
            capture: String::new(),
            custom_keys: BTreeMap::new(),
        }
    }
}
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}
pub fn storage() -> PathBuf {
    std::env::var_os("XPLAYER_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("Library/Application Support/Xplayer"))
}
impl Library {
    pub fn load() -> Self {
        let current = storage().join("library.json");
        // Import the previous build's profile once. Custom profiles are always isolated.
        let source = if std::env::var_os("XPLAYER_DATA").is_none() && !current.exists() {
            home().join("Library/Application Support/Ember/library.json")
        } else {
            current
        };
        let mut lib: Self = fs::read(source)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        lib.validate_lists();
        // The saved queue controls playback, never the initial sidebar.
        lib.viewing = 0;
        for path in lib.positions.keys() {
            if !lib.position_order.contains(path) {
                lib.position_order.push(path.clone());
            }
        }
        if lib.remember && !lib.last.is_empty() {
            lib.temporary.add(lib.last.clone());
            lib.temporary.index = lib.index.min(lib.temporary.items.len() - 1);
        }
        lib
    }
    pub fn save(&self) -> std::io::Result<()> {
        let folder = storage();
        fs::create_dir_all(&folder)?;
        let tmp = folder.join(format!("library.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, folder.join("library.json"))
    }
    pub fn can_remember(&self, at: std::time::Instant) -> bool {
        self.remember && self.cleared_at.is_none_or(|t| at > t)
    }
    pub fn clear_history(&mut self) {
        // Every session shares this boundary, including pending opens. An old
        // timer, late FILE_LOADED event or shutdown must not undo a clear.
        self.cleared_at = Some(std::time::Instant::now());
        self.clear_progress();
        self.last.clear();
        self.index = 0;
        self.clear_recent();
    }
    pub fn clear_recent(&mut self) {
        self.recent_cleared = Some(std::time::Instant::now());
        self.opened.clear();
        self.recent.clear();
        self.watched.clear();
    }
    pub fn forget(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.watched.remove(path);
        // Reject a late load event for this path without affecting other opens.
        self.opened
            .insert(path.to_owned(), std::time::Instant::now());
    }
    // Decoders can finish opening in arbitrary order. Persist only successful
    // opens, ordered by the request, including simultaneous multi-file drops.
    pub fn touch(&mut self, item: &str, at: std::time::Instant, duration: f64) {
        if !self.can_remember(at) || self.recent_cleared.is_some_and(|t| at <= t) {
            return;
        }
        if self
            .opened
            .get(item)
            .is_some_and(|previous| *previous >= at)
        {
            return;
        }
        self.recent.retain(|p| p != item);
        let index = self
            .recent
            .partition_point(|p| self.opened.get(p).is_some_and(|t| *t > at));
        self.opened.insert(item.to_owned(), at);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.watched.insert(item.into(), (now, duration.max(0.)));
        self.recent.insert(index, item.to_owned());
        if self.recent.len() > 50 {
            for path in self.recent.drain(50..) {
                self.opened.remove(&path);
                self.watched.remove(&path);
            }
        }
    }
    pub fn progress(&mut self, path: &str, pos: f64, duration: f64) {
        if !self.remember || !self.resume || path.is_empty() {
            return;
        }
        let save = pos >= 3. && (duration - pos) > 3.;
        if self.playing != 0 {
            if save {
                self.playback_progress().insert(path.into(), pos);
            } else {
                self.playback_progress().remove(path);
            }
        }
        // Keep resume points bounded independently of the visible history.
        self.position_order.retain(|p| p != path);
        if save {
            self.position_order.insert(0, path.into());
            if self.position_order.len() > 100 {
                for old in self.position_order.drain(100..) {
                    self.positions.remove(&old);
                }
            }
            self.positions.insert(path.into(), pos);
        } else {
            self.positions.remove(path);
        }
    }
    pub fn capture_dir(&self) -> PathBuf {
        if self.capture.is_empty() {
            home().join("Pictures/Xplayer")
        } else {
            PathBuf::from(&self.capture)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        assert_eq!(clock(3662.), "01:01:02");
        assert_eq!(parse_time("1:02:03.5"), Some(3723.5));
        for s in ["1:60", "-1", "NaN", "0::1", "inf"] {
            assert_eq!(parse_time(s), None)
        }
    }
    #[test]
    fn concurrent_recent_requests_are_deduplicated_and_bounded() {
        let mut lib = Library::default();
        let at = std::time::Instant::now();
        for i in (0..55).rev() {
            lib.touch(
                &i.to_string(),
                at + std::time::Duration::from_millis(i),
                10.,
            );
        }
        lib.touch("54", at, 10.);
        assert_eq!(lib.recent.len(), 50);
        assert_eq!(lib.opened.len(), 50);
        assert_eq!(lib.recent.first().unwrap(), "54");
        assert_eq!(lib.recent.last().unwrap(), "5");
        lib.clear_history();
        lib.touch("late", at, 10.);
        assert!(lib.recent.is_empty());
        lib.remember = false;
        lib.touch("a", at, 10.);
        assert!(lib.recent.is_empty() && lib.opened.is_empty());
    }
    #[test]
    fn recent_is_a_protected_view_and_resume_is_independent() {
        let mut l = Library::default();
        let at = std::time::Instant::now();
        l.touch("movie", at, 90.);
        l.progress("movie", 23., 90.);
        assert_eq!(l.sidebar_title(), "最近观看");
        assert!(l.name_list("最近观看", true, false).is_err());
        assert!(l.name_list("别名", false, false).is_err());
        l.name_list("剧集", true, true).unwrap();
        let id = l.viewing;
        assert_eq!(l.sidebar_paths(), ["movie"]);
        l.select_list(0);
        l.forget("movie");
        l.touch("movie", at, 90.);
        assert_eq!(l.sidebar_count(), 0);
        l.clear_recent();
        l.touch("late", at, 90.);
        assert!(l.recent.is_empty() && l.watched.is_empty());
        l.touch(
            "other",
            std::time::Instant::now() + std::time::Duration::from_millis(1),
            60.,
        );
        let restored: Library = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(restored.sidebar_paths(), ["other"]);
        assert_eq!(restored.list(id).paths(), ["movie"]);
        assert_eq!(restored.positions["movie"], 23.);
    }
    #[test]
    fn older_profile_preserves_history_and_defaults() {
        let profile:Library=serde_json::from_str(r#"{"volume":32,"recent":["a.mkv"],"positions":{"a.mkv":34},"custom_keys":{"j":"space"}}"#).unwrap();
        assert_eq!(profile.volume, 32.);
        assert!(profile.hardware);
        assert_eq!(profile.positions[&profile.recent[0]], 34.);
        assert_eq!(profile.custom_keys["j"], "space");
    }
    #[test]
    fn order() {
        assert!(natural(Path::new("第2集.mp4")) < natural(Path::new("第10集.mp4")))
    }
    #[test]
    fn resume() {
        let mut d = Library::default();
        d.progress("a", 16., 40.);
        assert_eq!(d.positions["a"], 16.);
        d.progress("a", 39., 40.);
        assert!(d.positions.is_empty())
    }
    #[test]
    fn playlists() {
        let p = std::env::temp_dir().join(format!("xplayer-playlists-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        let f = p.join("测试 空格.mp4");
        fs::write(&f, "").unwrap();
        let entries = vec![
            f.to_string_lossy().into_owned(),
            "https://example.org/a".to_owned(),
        ];
        for dpl in [false, true] {
            let file = p.join(if dpl { "x.dpl" } else { "x.m3u" });
            fs::write(&file, playlist_text(&entries, dpl)).unwrap();
            assert_eq!(expand(&[file.to_string_lossy().into_owned()]), entries)
        }
        fs::write(p.join("loop.m3u"), "loop.m3u\n测试 空格.mp4\n").unwrap();
        assert_eq!(
            expand(&[p.join("loop.m3u").to_string_lossy().into_owned()]),
            &entries[..1]
        );
        assert!(expand(&["unknown://no".into()]).is_empty());
        fs::remove_dir_all(p).unwrap();
    }
}
