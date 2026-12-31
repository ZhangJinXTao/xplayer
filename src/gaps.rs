//! Opt-in handling for local recordings containing long holds in the sample table.
use std::{
    ffi::{CString, c_char, c_void},
    path::Path,
    time::{Duration, Instant},
};
unsafe extern "C" {
    fn xplayer_find_gap(path: *const c_char, position: f64) -> *mut c_void;
    fn xplayer_gap_result(ticket: *mut c_void) -> f64;
    fn xplayer_drop_gap(ticket: *mut c_void);
}
struct Ticket(*mut c_void);
impl Drop for Ticket {
    fn drop(&mut self) {
        unsafe { xplayer_drop_gap(self.0) }
    }
}
#[derive(Default)]
pub struct Watch {
    hold: Option<(f64, Instant)>,
    ticket: Option<Ticket>,
    attempted: bool,
}
impl Watch {
    pub fn target(
        &mut self,
        position: f64,
        duration: f64,
        path: &str,
        now: Instant,
    ) -> Option<f64> {
        if !position.is_finite() || position < 0. || duration <= position + 1. {
            return None;
        }
        let (last, since) = *self.hold.get_or_insert((position, now));
        if (position - last).abs() > 0.0001 {
            *self = Self {
                hold: Some((position, now)),
                ..Self::default()
            };
            return None;
        }
        if now.duration_since(since) < Duration::from_millis(350) {
            return None;
        }
        if !self.attempted {
            self.attempted = true;
            let file = Path::new(path);
            if !file.is_absolute()
                || !matches!(
                    file.extension()?.to_str()?.to_ascii_lowercase().as_str(),
                    "mp4" | "mov" | "m4v"
                )
            {
                return None;
            }
            let path = CString::new(path).ok()?;
            let raw = unsafe { xplayer_find_gap(path.as_ptr(), position) };
            if !raw.is_null() {
                self.ticket = Some(Ticket(raw));
            }
        }
        let target = unsafe { xplayer_gap_result(self.ticket.as_ref()?.0) };
        if target > position + 0.98 && target < duration {
            self.ticket = None;
            Some(target)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_probe_moving_video_or_urls() {
        let start = Instant::now();
        let mut watch = Watch::default();
        for n in 1..12 {
            let t = start + Duration::from_millis(100 * n);
            assert!(watch.target(n as f64, 50., "/a.mp4", t).is_none());
            assert!(!watch.attempted);
        }
        assert!(
            watch
                .target(
                    11.,
                    50.,
                    "https://invalid.example/a.mp4",
                    start + Duration::from_secs(2)
                )
                .is_none()
        );
        assert!(watch.attempted && watch.ticket.is_none());
    }
}
