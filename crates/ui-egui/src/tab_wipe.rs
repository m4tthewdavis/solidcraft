//! Switching design tabs wipes the new design in across the view, from the side of the tab
//! switched to: a tab to the right comes in from the right, one to the left from the left. The old
//! picture goes at once and a soft edge of the view's own background sweeps off it over 0.3
//! seconds, uncovering the new design. Only the picture moves: the switch itself happens at once,
//! and nothing waits for the wipe. With the app's motion off (a zero animation time) there is none.

use crate::SolveApp;

/// How long the new design takes to come in, in seconds.
const SECONDS: f32 = 0.3;
/// The soft edge's width, as a share of the view's width.
const EDGE: f32 = 0.2;

/// A wipe under way: the tab it brings in, the side it comes from, and when its first frame was
/// drawn (egui's time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TabWipe {
    tab: u64,
    /// The tab switched to is after the old one (to its right): the new design comes in from the right.
    forward: bool,
    started: Option<f64>,
}

impl TabWipe {
    #[cfg(test)]
    pub(crate) fn tab(self) -> u64 {
        self.tab
    }
    #[cfg(test)]
    pub(crate) fn forward(self) -> bool {
        self.forward
    }
}

/// Wipe in the design tab just switched to ([`crate::documents::switch`]), from the right when
/// it is `forward` of the old one.
pub(crate) fn start(app: &mut SolveApp, forward: bool) {
    let tab = app.docs.active_tab();
    app.docs.tab_wipe = Some(TabWipe { tab, forward, started: None });
}

/// How far the wipe has gone at `now`: 0 at its first frame, easing out to 1 over `duration`
/// seconds. `None` once it is over, or when it has no duration.
fn progress(wipe: &mut TabWipe, now: f64, duration: f32) -> Option<f32> {
    if !duration.is_finite() || duration <= 0.0 || !now.is_finite() {
        return None;
    }
    let started = *wipe.started.get_or_insert(now);
    let linear = ((now - started) / f64::from(duration)) as f32;
    // A clock that went back starts the wipe again rather than holding the cover.
    if linear < 0.0 {
        wipe.started = Some(now);
        return Some(0.0);
    }
    (linear < 1.0).then(|| solidcraft_theme::panel_motion_ease(linear))
}

/// One band of the cover: from `x0` to `x1`, its opacity going from `a0` to `a1`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    x0: f32,
    x1: f32,
    a0: f32,
    a1: f32,
}

/// The cover over a view from `left` to `right` when the wipe has gone `p` of the way: the solid
/// part still hiding the new design, and its soft edge. Coming in from the right (`forward`), the
/// cover keeps to the left and its edge travels from the right side off the left one.
fn cover(left: f32, right: f32, p: f32, forward: bool) -> [Band; 2] {
    let width = (right - left).max(0.0);
    let edge = width * EDGE;
    // The edge starts just outside the side the new design comes from and ends past the other.
    let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 1.0 };
    let travel = (width + edge) * (1.0 - p);
    if forward {
        let x = left - edge + travel;
        [Band { x0: left, x1: x.max(left), a0: 1.0, a1: 1.0 }, Band { x0: x, x1: x + edge, a0: 1.0, a1: 0.0 }]
    } else {
        let x = right + edge - travel;
        [Band { x0: x.min(right), x1: right, a0: 1.0, a1: 1.0 }, Band { x0: x - edge, x1: x, a0: 0.0, a1: 1.0 }]
    }
}

/// Paint the cover over the view's picture and its overlays in `rect`: the view's background
/// again, wiped away a little more each frame. Only views of the tab being brought in are covered;
/// a view window drawing another design this frame is left alone.
pub(crate) fn paint(app: &mut SolveApp, painter: &egui::Painter, rect: egui::Rect) {
    let Some(mut wipe) = app.docs.tab_wipe else { return };
    if wipe.tab != app.docs.current_tab() {
        return;
    }
    let ctx = painter.ctx().clone();
    let duration = if solidcraft_theme::panel_motion_duration(&ctx, false) > 0.0 { SECONDS } else { 0.0 };
    let Some(p) = progress(&mut wipe, ctx.input(|i| i.time), duration) else {
        app.docs.tab_wipe = None;
        return;
    };
    app.docs.tab_wipe = Some(wipe);
    let t = solidcraft_theme::Tokens::get();
    let white = egui::epaint::WHITE_UV;
    let mut colours = vec![(rect.top(), t.viewport_top, white.y)];
    colours.extend(t.viewport_middle.map(|middle| (rect.center().y, middle, white.y)));
    colours.push((rect.bottom(), t.viewport_bottom, white.y));
    let picture = crate::gpu::background_picture_for_cover(app, &ctx, rect);
    for band in cover(rect.left(), rect.right(), p, wipe.forward) {
        if band.x1 <= band.x0 || band.x1 <= rect.left() || band.x0 >= rect.right() {
            continue;
        }
        painter.add(band_mesh(band, egui::TextureId::default(), &colours, (white.x, white.x)));
        if let Some((texture, uv)) = picture {
            let u = |x: f32| egui::lerp(uv.left()..=uv.right(), (x - rect.left()) / rect.width().max(1.0));
            let rows = [(rect.top(), egui::Color32::WHITE, uv.top()), (rect.bottom(), egui::Color32::WHITE, uv.bottom())];
            painter.add(band_mesh(band, texture, &rows, (u(band.x0), u(band.x1))));
        }
    }
    ctx.request_repaint();
}

/// A band of the cover as a mesh of `texture`, down its `rows` (y, colour, the texture's v there),
/// the texture's u going from `u.0` on the band's left to `u.1` on its right. The band's opacity
/// multiplies each colour.
fn band_mesh(band: Band, texture: egui::TextureId, rows: &[(f32, egui::Color32, f32)], u: (f32, f32)) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    for &(y, colour, v) in rows {
        mesh.vertices.push(egui::epaint::Vertex { pos: egui::pos2(band.x0, y), uv: egui::pos2(u.0, v), color: colour.gamma_multiply(band.a0) });
        mesh.vertices.push(egui::epaint::Vertex { pos: egui::pos2(band.x1, y), uv: egui::pos2(u.1, v), color: colour.gamma_multiply(band.a1) });
    }
    // Row r's corners are vertices 2r (left) and 2r + 1 (right).
    for row in 1..rows.len() as u32 {
        let (top_left, top_right, bottom_left, bottom_right) = (2 * row - 2, 2 * row - 1, 2 * row, 2 * row + 1);
        mesh.add_triangle(top_left, top_right, bottom_right);
        mesh.add_triangle(top_left, bottom_right, bottom_left);
    }
    egui::Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> TabWipe {
        TabWipe { tab: 1, forward: true, started: None }
    }

    /// The wipe starts covering everything, eases out (quickly at first) and is over after the
    /// duration.
    #[test]
    fn the_wipe_eases_out_and_ends() {
        let mut wipe = fresh();
        assert_eq!(progress(&mut wipe, 10.0, SECONDS), Some(0.0), "the first frame shows only the background");
        let quarter = progress(&mut wipe, 10.0 + f64::from(SECONDS) * 0.25, SECONDS).unwrap();
        let half = progress(&mut wipe, 10.0 + f64::from(SECONDS) * 0.5, SECONDS).unwrap();
        assert!(quarter > 0.5 && half > quarter && half < 1.0, "ease-out: {quarter} then {half}");
        assert_eq!(progress(&mut wipe, 10.0 + f64::from(SECONDS), SECONDS), None, "over after the duration");
    }

    /// Motion off, or a clock that is no number, shows the new design at once.
    #[test]
    fn no_motion_or_a_bad_clock_shows_the_design_at_once() {
        assert_eq!(progress(&mut fresh(), 1.0, 0.0), None);
        assert_eq!(progress(&mut fresh(), 1.0, f32::NAN), None);
        assert_eq!(progress(&mut fresh(), f64::NAN, SECONDS), None);
        assert_eq!(progress(&mut fresh(), f64::INFINITY, SECONDS), None);
    }

    /// A clock that goes back never leaves the view covered: the wipe begins again from there.
    #[test]
    fn a_clock_going_back_restarts_the_wipe() {
        let mut wipe = fresh();
        progress(&mut wipe, 10.0, SECONDS);
        assert_eq!(progress(&mut wipe, 5.0, SECONDS), Some(0.0));
        assert_eq!(progress(&mut wipe, 5.0 + f64::from(SECONDS), SECONDS), None);
    }

    /// How much of the view from 0 to 100 a band covers, counting its soft edge at half.
    fn covered(bands: [Band; 2]) -> f32 {
        bands.iter().map(|b| (b.x1.min(100.0) - b.x0.max(0.0)).max(0.0) * if b.a0 == b.a1 { 1.0 } else { 0.5 }).sum()
    }

    /// The cover hides the whole view at the start and none of it at the end, uncovering the
    /// side the new design comes from first.
    #[test]
    fn the_new_design_comes_in_from_the_side_of_its_tab() {
        for forward in [true, false] {
            assert_eq!(covered(cover(0.0, 100.0, 0.0, forward)), 100.0, "all covered at the start ({forward})");
            assert_eq!(covered(cover(0.0, 100.0, 1.0, forward)), 0.0, "none covered at the end ({forward})");
            let [solid, edge] = cover(0.0, 100.0, 0.5, forward);
            if forward {
                assert_eq!(solid.x0, 0.0, "from the right: the cover keeps to the left");
                assert!(edge.x0 == solid.x1 && edge.a0 > edge.a1, "and fades out to its right");
            } else {
                assert_eq!(solid.x1, 100.0, "from the left: the cover keeps to the right");
                assert!(edge.x1 == solid.x0 && edge.a1 > edge.a0, "and fades out to its left");
            }
        }
        let mut last = 100.0;
        for step in 1..=10 {
            let now = covered(cover(0.0, 100.0, step as f32 / 10.0, true));
            assert!(now < last, "the cover only shrinks: {now} after {last}");
            last = now;
        }
    }

    /// A view with no width, or a progress that is no number, gives a cover of finite bands
    /// that hide nothing.
    #[test]
    fn degenerate_views_hide_nothing() {
        for bands in [cover(10.0, 10.0, 0.5, true), cover(10.0, 0.0, 0.5, false), cover(0.0, 100.0, f32::NAN, true)] {
            assert!(bands.iter().all(|b| b.x0.is_finite() && b.x1.is_finite()), "{bands:?}");
        }
        assert_eq!(covered(cover(0.0, 100.0, f32::NAN, false)), 0.0, "no number: the wipe is over");
    }
}
