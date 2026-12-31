//! Logical points. Free-form rectangles and split positions are normalized to
//! the video area so moving between monitors preserves the arrangement.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(1.),
            h: h.max(1.),
        }
    }
    pub fn scaled(self, w: f32, h: f32) -> Self {
        Self {
            x: self.x * w,
            y: self.y * h,
            w: self.w * w,
            h: self.h * h,
        }
    }
    pub fn adjust(mut self, dx: f32, dy: f32, size: bool, width: f32, height: f32) -> Self {
        if size {
            self.w = (self.w + dx).clamp(190f32.min(width - self.x), width - self.x);
            self.h = (self.h + dy).clamp(108f32.min(height - self.y), height - self.y);
        } else {
            self.x = (self.x + dx).clamp(0., (width - self.w).max(0.));
            self.y = (self.y + dy).clamp(0., (height - self.h).max(0.));
        }
        self.scaled(width.recip(), height.recip())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Auto,
    Columns,
    Main,
    Grid,
    Free,
}
impl Mode {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Auto, "自动"),
        (Self::Columns, "并排"),
        (Self::Main, "主次"),
        (Self::Grid, "网格"),
        (Self::Free, "自由"),
    ];
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
    Both,
}
#[derive(Default)]
pub struct Plan {
    pub tiles: Vec<Rect>,
    pub handles: Vec<(Axis, Rect)>,
}
// Progress, pointer motion, and sidebar animation do not affect geometry.
// Reuse the packed rows until the window or a display aspect actually changes.
#[derive(Default)]
pub struct PackedRows {
    size: (f32, f32),
    aspects: Vec<f32>,
    fill: bool,
    plan: Plan,
}
impl PackedRows {
    pub fn get(
        &mut self,
        aspects: impl Iterator<Item = f32> + Clone,
        w: f32,
        h: f32,
        fill: bool,
    ) -> &Plan {
        if self.size != (w, h)
            || self.fill != fill
            || !aspects.clone().eq(self.aspects.iter().copied())
        {
            self.size = (w, h);
            self.aspects.clear();
            self.aspects.extend(aspects);
            self.fill = fill;
            self.plan = if fill {
                fullscreen(&self.aspects, w, h)
            } else {
                compact(&self.aspects, w, h, AUTO_GAP)
            };
        }
        &self.plan
    }
}
pub const AUTO_GAP: f32 = 2.;
pub const GAP: f32 = 9.;
// Use the display aspect ratio (including non-square pixels). Divide a
// sequence into contiguous rows, preserving the user's drag order. Each row
// shares a height, fills the available width, and scales down as a unit if
// the complete stack would be taller than the window.
fn compact(aspects: &[f32], w: f32, h: f32, gap: f32) -> Plan {
    rows(aspects, w, h, gap, false).0
}

fn fullscreen(aspects: &[f32], w: f32, h: f32) -> Plan {
    // Keep the usual row order. On unusually wide/tall screens, try
    // columns only if this saves a substantial amount of the picture.
    let (plan, coverage) = rows(aspects, w, h, AUTO_GAP, true);
    if coverage < 0.80 {
        let vertical = aspects.iter().map(|a| a.recip()).collect::<Vec<_>>();
        let (mut other, score) = rows(&vertical, h, w, AUTO_GAP, true);
        if score > coverage + 0.12 {
            for r in &mut other.tiles {
                *r = Rect::new(r.y, r.x, r.h, r.w);
            }
            return other;
        }
    }
    plan
}

fn rows(aspects: &[f32], w: f32, h: f32, gap: f32, fill: bool) -> (Plan, f32) {
    let n = aspects.len();
    if n == 0 {
        return (Plan::default(), 0.);
    }
    let mut sums = Vec::with_capacity(n + 1);
    sums.push(0.);
    for &a in aspects {
        let a = if a.is_finite() && a > 0. { a } else { 16. / 9. };
        sums.push(sums.last().copied().unwrap() + a);
    }
    let mut best = Vec::new();
    let mut score = 0.;
    let mut rows = Vec::new();
    let mut scale = 1.;
    for count in 1..=n {
        let available = h - gap * (count - 1) as f32;
        if available <= 0. {
            break;
        }
        rows.clear();
        let mut first = 0;
        let mut height = 0.;
        let mut area = 0.;
        for remaining in (1..=count).rev() {
            let target = sums[first] + (sums[n] - sums[first]) / remaining as f32;
            let mut end = first + 1;
            while end <= n - remaining
                && (sums[end + 1] - target).abs() <= (sums[end] - target).abs()
            {
                end += 1
            }
            let width = (w - gap * (end - first - 1) as f32).max(1.);
            let rh = width / (sums[end] - sums[first]).max(0.001);
            rows.push((first, end, rh));
            height += rh;
            area += width * rh;
            first = end;
        }
        let factor = (available / height).min(1.);
        let occupied = area * factor * factor;
        if occupied > score {
            score = occupied;
            scale = factor;
            best.clone_from(&rows);
        }
    }
    let gutters = gap * best.len().saturating_sub(1) as f32;
    let natural = best.iter().map(|r| r.2).sum::<f32>();
    let mut y = if fill {
        0.
    } else {
        ((h - gutters - natural * scale) * 0.5).max(0.)
    };
    // In fullscreen only the inner seams consume space. Split leftover
    // height proportionally. The renderer covers each cell without stretching.
    let vertical = if fill { (h - gutters) / natural } else { scale };
    let horizontal = if fill { 1. } else { scale };
    let mut p = Plan::default();
    for (start, end, height) in best {
        let rh = height * vertical;
        let width =
            (sums[end] - sums[start]) * height * horizontal + gap * (end - start - 1) as f32;
        let mut x = ((w - width) * 0.5).max(0.);
        for i in start..end {
            let right = x + (sums[i + 1] - sums[i]) * height * horizontal;
            p.tiles.push(Rect::new(
                x.round(),
                y.round(),
                right.round() - x.round(),
                (y + rh).round() - y.round(),
            ));
            x = right + gap;
        }
        y += rh + gap;
    }
    (p, score / (w * h))
}

impl Rect {
    pub fn distance(self, x: f32, y: f32) -> f32 {
        let dx = x - x.clamp(self.x, self.x + self.w);
        let dy = y - y.clamp(self.y, self.y + self.h);
        dx * dx + dy * dy
    }
    pub fn snap(self, bounds: (f32, f32), others: impl Iterator<Item = Rect>) -> Self {
        let (w, h) = bounds;
        let (mut dx, mut dy) = (10f32, 10f32);
        let mut align = |x: f32, y: f32| {
            if x.abs() < dx.abs() {
                dx = x
            }
            if y.abs() < dy.abs() {
                dy = y
            }
        };
        align(-self.x, -self.y);
        align(w - self.x - self.w, h - self.y - self.h);
        for r in others {
            align(r.x - self.x, r.y - self.y);
            align(r.x + r.w - self.x - self.w, r.y + r.h - self.y - self.h);
            align(r.x + r.w + 2. - self.x, r.y + r.h + 2. - self.y);
            align(r.x - 2. - self.x - self.w, r.y - 2. - self.y - self.h);
        }
        self.adjust(
            if dx < 10. { dx } else { 0. },
            if dy < 10. { dy } else { 0. },
            false,
            w,
            h,
        )
    }
}

pub fn plan(mode: Mode, n: usize, w: f32, h: f32, cuts: Option<(f32, f32)>, gap: f32) -> Plan {
    debug_assert_ne!(mode, Mode::Auto);
    let mut p = Plan::default();
    if n == 0 {
        return p;
    }
    let r = Rect::new;
    if n == 1 {
        p.tiles.push(r(0., 0., w, h));
        return p;
    }
    let main = mode == Mode::Main;
    let (sx, sy) = cuts.unwrap_or((
        if main {
            0.654
        } else if mode == Mode::Columns {
            1. / n as f32
        } else {
            0.5
        },
        0.5,
    ));
    let x = (w * sx).round();
    let y = (h * sy).round();
    let g = gap / 2.;
    let a = x + g;
    let b = y + g;
    let vertical = (Axis::X, r(x - g, 0., gap, h));
    let horizontal = (Axis::Y, r(0., y - g, w, gap));
    let both = (Axis::Both, r(x - 8., y - 8., 16., 16.));
    if n == 2 {
        if w >= h || mode == Mode::Columns {
            p.tiles.extend([r(0., 0., x - g, h), r(a, 0., w - a, h)]);
            if mode != Mode::Free {
                p.handles.push(vertical);
            }
        } else {
            p.tiles.extend([r(0., 0., w, y - g), r(0., b, w, h - b)]);
            if mode != Mode::Free {
                p.handles.push(horizontal);
            }
        }
    } else if main || mode == Mode::Columns {
        p.tiles.push(r(0., 0., x - g, h));
        p.handles.push(vertical);
        if main && n == 3 {
            p.tiles
                .extend([r(a, 0., w - a, y - g), r(a, b, w - a, h - b)]);
            p.handles.extend([(Axis::Y, r(a, y - g, w - a, gap)), both]);
        } else {
            // With many secondary panes a global bar could obscure an
            // entire row. Put the extra height in the end rows permanently.
            let (top, bottom) = if main && (h + gap) / ((n - 1) as f32) < 145. {
                (super::HEADER - gap, super::MULTI_FOOT - gap)
            } else {
                (0., 0.)
            };
            let step = if main {
                h + gap - top - bottom
            } else {
                w - a + gap
            } / (n - 1) as f32;
            for i in 0..n - 1 {
                let off = i as f32 * step;
                p.tiles.push(if main {
                    let y = if i == 0 { 0. } else { top + off };
                    let end = if i == n - 2 {
                        h
                    } else {
                        top + off + step - gap
                    };
                    r(a, y, w - a, end - y)
                } else {
                    r(a + off, 0., step - gap, h)
                });
            }
        }
    } else if (n == 3 || n == 4) && mode != Mode::Free {
        p.tiles.extend([
            r(0., 0., x - g, y - g),
            r(a, 0., w - a, y - g),
            r(0., b, if n == 3 { w } else { x - g }, h - b),
        ]);
        if n == 4 {
            p.tiles.push(r(a, b, w - a, h - b))
        }
        p.handles.extend([
            if n == 4 {
                vertical
            } else {
                (Axis::X, r(x - g, 0., gap, y - g))
            },
            horizontal,
            both,
        ]);
    } else {
        let cols = (((n as f32 * w / h * 0.62).sqrt().round() as usize).max(1)).min(n);
        let rows = n.div_ceil(cols);
        let dy = (h + gap) / rows as f32;
        for j in 0..rows {
            let count = (n - p.tiles.len()).div_ceil(rows - j);
            let dx = (w + gap) / count as f32;
            for i in 0..count {
                p.tiles
                    .push(r(i as f32 * dx, j as f32 * dy, dx - gap, dy - gap))
            }
        }
    }
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_placement() {
        for (w, h) in [(1260., 620.), (620., 1260.), (991., 643.)] {
            for n in 1..=16 {
                let p = compact(&vec![16. / 9.; n], w, h, 2.);
                assert_eq!(p.tiles.len(), n);
                for (i, a) in p.tiles.iter().enumerate() {
                    assert!(
                        a.x >= 0. && a.y >= 0. && a.x + a.w <= w + 0.01 && a.y + a.h <= h + 0.01
                    );
                    for b in &p.tiles[..i] {
                        assert!(
                            a.x + a.w <= b.x
                                || b.x + b.w <= a.x
                                || a.y + a.h <= b.y
                                || b.y + b.h <= a.y
                        )
                    }
                }
            }
        }
        assert_eq!(
            plan(Mode::Columns, 2, 1280., 660., None, 10.).tiles[0].w,
            635.
        );
        assert_eq!(plan(Mode::Main, 3, 1280., 660., None, 10.).handles.len(), 3);
        assert_eq!(
            plan(Mode::Grid, 4, 1280., 660., None, 10.).tiles[3],
            Rect::new(645., 335., 635., 325.)
        );
    }
    #[test]
    fn fullscreen_uses_every_edge_and_retains_interior_seams() {
        let p = 9. / 16.;
        let l = 16. / 9.;
        let a = [p, l, p, p, p, p, l];
        let mut cache = PackedRows::default();
        for (w, h) in [
            (1000., 650.),
            (1920., 1080.),
            (3440., 1440.),
            (1080., 1920.),
            (1512., 982.),
            (641., 371.),
        ] {
            for n in 2..=7 {
                let plan = cache.get(a[..n].iter().copied(), w, h, true);
                assert_eq!(plan.tiles.len(), n);
                let mut area = 0.;
                for (i, t) in plan.tiles.iter().enumerate() {
                    area += t.w * t.h;
                    assert!(t.x >= 0. && t.y >= 0. && t.x + t.w <= w && t.y + t.h <= h);
                    for b in &plan.tiles[..i] {
                        assert!(
                            t.x + t.w <= b.x
                                || t.y + t.h <= b.y
                                || b.x + b.w <= t.x
                                || b.y + b.h <= t.y
                        );
                    }
                }
                assert!(plan.tiles.iter().any(|r| r.y == 0.));
                assert!(plan.tiles.iter().any(|r| r.y + r.h == h));
                assert!(plan.tiles.iter().any(|r| r.x == 0.));
                assert!(plan.tiles.iter().any(|r| r.x + r.w == w));
                assert!(area >= w * h * 0.975);
            }
        }
        let window = cache.get(a.into_iter(), 1000., 650., false).tiles.clone();
        assert!(window[0].y > 0.);
        assert_eq!(cache.get(a.into_iter(), 1000., 650., true).tiles[0].y, 0.);
        assert_eq!(cache.get(a.into_iter(), 1000., 650., false).tiles, window);
    }
    #[test]
    fn seven_main_keeps_room_for_clicks_under_overlay_bars() {
        let p = plan(Mode::Main, 7, 640. - 2. * GAP, 370. - 2. * GAP, None, GAP);
        for t in &p.tiles {
            let visible = (GAP + t.y + t.h).min(370. - super::super::MULTI_FOOT)
                - (GAP + t.y).max(super::super::HEADER);
            assert!(visible >= 30.);
        }
    }
    #[test]
    fn seven_mixed_compact_and_snap() {
        let p = 9. / 16.;
        let l = 16. / 9.;
        let a = [p, l, p, p, p, p, l];
        let tiles = compact(&a, 996., 647., 2.).tiles;
        assert_eq!(tiles.len(), 7);
        let mut used = 0.;
        for (i, t) in tiles.iter().enumerate() {
            assert!((t.w - t.h * a[i]).abs() < 2.);
            used += t.w * t.h;
            if i > 0 && t.y == tiles[i - 1].y {
                assert_eq!(t.h, tiles[i - 1].h);
                assert_eq!(t.x, tiles[i - 1].x + tiles[i - 1].w + 2.);
            }
        }
        assert!(used > 996. * 647. * 0.94, "{tiles:?}");
        let a = Rect::new(204., 6., 100., 180.);
        let s = a
            .snap((900., 500.), [Rect::new(0., 0., 200., 180.)].into_iter())
            .scaled(900., 500.);
        assert!((s.x - 202.).abs() < 0.01 && s.y == 0.);
    }
    #[test]
    fn free_move_size_and_scale() {
        let a = Rect::new(100., 50., 400., 300.);
        let b = a.adjust(999., 999., false, 1000., 600.).scaled(1000., 600.);
        assert!((b.x - 600.).abs() < 0.01 && (b.y - 300.).abs() < 0.01);
        let c = a
            .adjust(-500., -500., true, 1000., 600.)
            .scaled(2000., 1200.);
        assert!((c.w - 380.).abs() < 0.01 && (c.h - 216.).abs() < 0.01);
    }
}
