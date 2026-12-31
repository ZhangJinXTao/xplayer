use super::*;

// Keep the windowed playlist preference separate from temporary edge reveals.
const HIDE_AFTER: Duration = Duration::from_secs(3);
const SLIDE: f32 = 0.16;

#[derive(Default)]
pub(super) struct Immersive {
    active: bool,
    pub header: bool,
    pub drawer: bool,
    pub over_controls: bool,
    pub amount: f32,
    from: f32,
    started: Option<Instant>,
}

impl Immersive {
    pub fn transition(&mut self, full: bool) -> bool {
        if self.active == full {
            return false;
        }
        *self = Self {
            active: full,
            ..Self::default()
        };
        true
    }
    pub fn reveal(&mut self, show: bool) {
        if self.drawer == show {
            return;
        }
        self.drawer = show;
        self.from = self.amount;
        self.started = Some(Instant::now());
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.started else {
            return false;
        };
        let t = (now.saturating_duration_since(start).as_secs_f32() / SLIDE).min(1.);
        let end = if self.drawer { 1. } else { 0. };
        self.amount = end + (self.from - end) * (1. - t).powi(3);
        if t >= 1. {
            self.started = None;
        }
        self.started.is_some()
    }
    pub fn motion(&mut self, x: f32, y: f32, width: f32, height: f32, dragging: bool) {
        if !self.active || dragging {
            return;
        }
        self.header = y <= HEADER || (self.header && y < HEADER + 6.);
        if x >= width - 5. && y >= HEADER && y < height - FOOT {
            self.reveal(true);
        } else if x < width - SIDE - 6. && self.drawer {
            self.reveal(false);
        }
        self.over_controls = self.header || y >= height - FOOT || self.drawer;
    }
}

impl Viewer {
    pub(super) fn sync_fullscreen(&mut self, w: &Window) {
        if self.immersive.transition(full(w)) {
            self.hidden = false;
            self.hover = None;
            self.last_motion = Instant::now();
            self.click = None;
            self.drag = None;
            self.board.stop_motion();
            self.board.menu = false;
            self.volume_drag = false;
            self.row_drag = None;
            // The green macOS window button bypasses Viewer::action. When
            // paused, wake the update loop to arm the first hide deadline.
            send(w, "refresh", "");
        }
    }
    pub(super) fn list_open(&self, w: &Window) -> bool {
        if full(w) {
            self.immersive.drawer
        } else {
            self.list && !self.clean(w)
        }
    }
    pub(super) fn top_visible(&self, w: &Window) -> bool {
        if full(w) {
            self.immersive.header || self.panes.len() > 1 && !self.hidden
        } else {
            !self.clean(w)
        }
    }
    pub(super) fn side_width(&self, w: &Window) -> f32 {
        if full(w) {
            (SIDE * self.immersive.amount).round()
        } else if self.list && !self.clean(w) {
            SIDE
        } else {
            0.
        }
    }
    pub(super) fn hide_delay(&self, w: &Window) -> Option<Duration> {
        (full(w)
            && (self.video() || self.panes.len() > 1)
            && self.state["hide"] == true
            && !self.immersive.over_controls
            && !self.immersive.drawer
            && !self.immersive.header
            && self.drag.is_none()
            && self.board.drag.is_none()
            && !self.board.menu
            && !self.volume_drag
            && self.hover.is_none())
        .then(|| HIDE_AFTER.saturating_sub(self.last_motion.elapsed()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Immersive, Instant};
    #[test]
    fn edges_and_reverse_slide() {
        let mut state = Immersive::default();
        state.transition(true);
        state.motion(999., 400., 1000., 650., false);
        assert!(state.drawer);
        state.tick(Instant::now() + Duration::from_millis(40));
        assert!(state.amount > 0. && state.amount < 1.);
        state.motion(600., 400., 1000., 650., false);
        assert!(!state.drawer);
        state.tick(Instant::now() + Duration::from_secs(1));
        assert_eq!(state.amount, 0.);
        state.motion(600., 1., 1000., 650., false);
        assert!(state.header);
        state.motion(650., 25., 1000., 650., false);
        assert!(state.header);
        state.motion(998., 600., 1000., 650., false);
        assert!(!state.header && state.over_controls && !state.drawer);
        state.transition(false);
        assert!(!state.over_controls);
    }
}
