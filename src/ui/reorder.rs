//! Live tile reordering. Hit-test the original slots, not the moving views:
//! a neighbor sliding under a stationary pointer must not swap itself back.
use super::{Id, Instant, layout::Rect};

const LIFT: f32 = 0.13;
const SLIDE: f32 = 0.21;
const DROP: f32 = 0.25;
const SNAP_MARGIN: f32 = 6.;

struct Held {
    id: Id,
    target: Id,
    slots: Vec<(Id, Rect)>,
    placeholder: Option<Rect>,
    origin: Rect,
    grab: (f32, f32),
    cursor: (f32, f32),
    since: Instant,
}

struct Slide {
    from: Vec<(Id, Rect)>,
    front: Id,
    since: Instant,
    duration: f32,
}

#[derive(Default)]
pub(super) struct Motion {
    held: Option<Held>,
    slide: Option<Slide>,
}

fn elapsed(now: Instant, since: Instant) -> f32 {
    now.saturating_duration_since(since).as_secs_f32()
}

// Critically damped easing for neighbors. Add a little spring to the
// landing only. Normalize the end points to finish on exact pixel bounds.
fn progress(t: f32, landing: bool) -> f32 {
    let curve = |s: f32| {
        let k = if landing {
            (5. * s).cos() + 1.4 * (5. * s).sin()
        } else {
            1. + 7. * s
        };
        1. - (-7. * s).exp() * k
    };
    curve(t.clamp(0., 1.)) / curve(1.)
}

impl Motion {
    pub fn target(&self) -> Option<Id> {
        self.held.as_ref().map(|h| h.target)
    }
    pub fn front(&self) -> Option<Id> {
        self.held
            .as_ref()
            .map(|h| h.id)
            .or_else(|| self.slide.as_ref().map(|s| s.front))
    }
    pub fn preview(&self) -> Option<(Id, Id)> {
        self.held.as_ref().map(|h| (h.id, h.target))
    }
    pub fn set_placeholder(&mut self, rect: Rect) {
        if let Some(h) = &mut self.held {
            h.placeholder = Some(rect);
        }
    }
    pub fn follow(
        &mut self,
        id: Id,
        press: (f32, f32),
        cursor: (f32, f32),
        areas: &[(Id, Rect)],
        now: Instant,
    ) {
        if self.held.is_none() {
            let Some(&(_, origin)) = areas.iter().find(|(k, _)| *k == id) else {
                return;
            };
            self.held = Some(Held {
                id,
                target: id,
                origin,
                slots: areas.to_vec(),
                placeholder: None,
                grab: (press.0 - origin.x, press.1 - origin.y),
                cursor,
                since: now,
            });
        }
        let h = self.held.as_mut().unwrap();
        h.cursor = cursor;
        let distance = |r: Rect| r.distance(cursor.0, cursor.1);
        // A wide video replacing a portrait can make the placeholder several
        // times wider. Keep the visible destination live across its full area.
        if h.placeholder
            .is_some_and(|r| distance(r) <= SNAP_MARGIN * SNAP_MARGIN)
        {
            return;
        }
        let Some(&(to, r)) = h
            .slots
            .iter()
            .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        else {
            return;
        };
        if to == h.target {
            return;
        }
        // Require a small excursion beyond the old slot to avoid chatter
        // at seams, without making narrow portrait panes hard to acquire.
        if let Some(&(_, old)) = h.slots.iter().find(|(k, _)| *k == h.target)
            && distance(old).sqrt() < distance(r).sqrt() + SNAP_MARGIN
        {
            return;
        }
        h.target = to;
        h.placeholder = None;
        self.slide = Some(Slide {
            front: id,
            from: areas.to_vec(),
            since: now,
            duration: SLIDE,
        });
    }

    // Capture the last displayed frame, including mid-slide positions. A
    // release outside the window animates back to the unchanged pane order.
    pub fn release(&mut self, areas: &[(Id, Rect)], now: Instant) -> Option<Id> {
        let h = self.held.take()?;
        self.slide = Some(Slide {
            front: h.id,
            from: areas.to_vec(),
            since: now,
            duration: DROP,
        });
        Some(h.target)
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        if self
            .slide
            .as_ref()
            .is_some_and(|s| elapsed(now, s.since) >= s.duration)
        {
            self.slide = None;
        }
        self.slide.is_some()
            || self
                .held
                .as_ref()
                .is_some_and(|h| elapsed(now, h.since) < LIFT)
    }
    pub fn position(&self, id: Id, target: Rect, now: Instant) -> Rect {
        if let Some(h) = &self.held
            && h.id == id
        {
            let scale = 1. - 0.045 * progress(elapsed(now, h.since) / LIFT, false);
            return Rect::new(
                h.cursor.0 - h.grab.0 * scale,
                h.cursor.1 - h.grab.1 * scale,
                h.origin.w * scale,
                h.origin.h * scale,
            );
        }
        let Some(s) = &self.slide else { return target };
        let Some(&(_, r)) = s.from.iter().find(|(k, _)| *k == id) else {
            return target;
        };
        if r == target {
            return target;
        }
        let t = progress(
            elapsed(now, s.since) / s.duration,
            self.held.is_none() && id == s.front,
        );
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Rect::new(
            mix(r.x, target.x),
            mix(r.y, target.y),
            mix(r.w, target.w),
            mix(r.h, target.h),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn pointer_is_anchored_and_neighbors_do_not_chase_it() {
        let now = Instant::now();
        let after = |ms| now + Duration::from_millis(ms);
        let a = Rect::new(0., 0., 150., 300.);
        let b = Rect::new(152., 0., 600., 300.);
        let slots = [(1, a), (2, b)];
        let mut motion = Motion::default();
        let press = (210., 120.);
        motion.follow(2, press, (129., 120.), &slots, now);
        assert_eq!(motion.target(), Some(1));
        let shifted = Rect::new(602., 0., 150., 300.);
        let middle = motion.position(1, shifted, after(55));
        assert!(middle.x > 0. && middle.x < shifted.x);
        let lifted = motion.position(2, b, after(55));
        assert!((lifted.x + 58. * lifted.w / b.w - 129.).abs() < 0.001);
        let frame = [(1, middle), (2, lifted)];
        motion.follow(2, press, (153., 120.), &frame, after(55));
        assert_eq!(motion.target(), Some(1));
        motion.set_placeholder(Rect::new(0., 0., 600., 300.));
        motion.follow(2, press, (210., 120.), &frame, after(55));
        assert_eq!(motion.target(), Some(1));
        motion.follow(2, press, (606., 120.), &frame, after(55));
        assert_eq!(motion.target(), Some(1));
        motion.follow(2, press, (607., 120.), &frame, after(55));
        assert_eq!(motion.target(), Some(2));
        assert_eq!(motion.position(1, a, after(55)), middle);
        assert_eq!(motion.release(&frame, after(55)), Some(2));
        assert_eq!(motion.position(2, b, after(55)), lifted);
        assert!(motion.tick(after(110)));
        let drop = motion.position(2, b, after(110));
        assert!(drop.x > lifted.x && drop.x < b.x);
        assert!(!motion.tick(after(310)));
        assert_eq!(motion.position(2, b, after(310)), b);
        assert!(motion.front().is_none());
    }
}
