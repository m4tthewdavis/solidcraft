//! Switching design tabs fades the new design in out of the view's background ("fade through").
//! Two unrelated designs crossfaded would show one through the other for a moment, so the old
//! picture goes at once and the new one comes up out of the background, over a fifth of a second.
//! Only the picture fades: the switch itself happens at once, and nothing waits for the fade.
//! With the app's motion off (a zero animation time) there is no fade.

use crate::SolveApp;

/// How long the new design takes to come in, in seconds.
const SECONDS: f32 = 0.2;

/// A fade under way: the tab it brings in, and when its first frame was drawn (egui's time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TabFade {
    tab: u64,
    started: Option<f64>,
}

impl TabFade {
    #[cfg(test)]
    pub(crate) fn tab(self) -> u64 {
        self.tab
    }
}

/// Fade in the design tab just switched to ([`crate::documents::switch`]).
pub(crate) fn start(app: &mut SolveApp) {
    let tab = app.docs.active_tab();
    app.docs.tab_fade = Some(TabFade { tab, started: None });
}

/// The veil's opacity at `now`: 1 at the fade's first frame, easing out to nothing over
/// `duration` seconds. `None` once the fade is over, or when it has no duration.
fn veil(fade: &mut TabFade, now: f64, duration: f32) -> Option<f32> {
    if !duration.is_finite() || duration <= 0.0 || !now.is_finite() {
        return None;
    }
    let started = *fade.started.get_or_insert(now);
    let progress = ((now - started) / f64::from(duration)) as f32;
    // A clock that went back starts the fade again rather than holding the veil.
    if progress < 0.0 {
        fade.started = Some(now);
        return Some(1.0);
    }
    (progress < 1.0).then(|| 1.0 - solidcraft_theme::panel_motion_ease(progress))
}

/// Paint the veil over the view's picture and its overlays in `rect`: the view's background
/// again, less opaque each frame. Only views of the tab being brought in are veiled; a view window
/// drawing another design this frame is left alone.
pub(crate) fn paint(app: &mut SolveApp, painter: &egui::Painter, rect: egui::Rect) {
    let Some(mut fade) = app.docs.tab_fade else { return };
    if fade.tab != app.docs.current_tab() {
        return;
    }
    let ctx = painter.ctx().clone();
    let duration = if solidcraft_theme::panel_motion_duration(&ctx, false) > 0.0 { SECONDS } else { 0.0 };
    let Some(alpha) = veil(&mut fade, ctx.input(|i| i.time), duration) else {
        app.docs.tab_fade = None;
        return;
    };
    app.docs.tab_fade = Some(fade);
    let t = solidcraft_theme::Tokens::get();
    let fade_colour = |c: egui::Color32| c.gamma_multiply(alpha);
    solidcraft_viewport_egui::paint_background(
        painter,
        rect,
        fade_colour(t.viewport_top),
        t.viewport_middle.map(fade_colour),
        fade_colour(t.viewport_bottom),
    );
    crate::gpu::paint_background_picture_veil(app, painter, rect, alpha);
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> TabFade {
        TabFade { tab: 1, started: None }
    }

    /// The veil starts opaque, eases out (quickly at first) and is gone after the duration.
    #[test]
    fn the_veil_eases_out_and_ends() {
        let mut fade = fresh();
        assert_eq!(veil(&mut fade, 10.0, SECONDS), Some(1.0), "the first frame shows only the background");
        let quarter = veil(&mut fade, 10.0 + f64::from(SECONDS) * 0.25, SECONDS).unwrap();
        let half = veil(&mut fade, 10.0 + f64::from(SECONDS) * 0.5, SECONDS).unwrap();
        assert!(quarter < 0.5 && half < quarter && half > 0.0, "ease-out: {quarter} then {half}");
        assert_eq!(veil(&mut fade, 10.0 + f64::from(SECONDS), SECONDS), None, "over after the duration");
    }

    /// Motion off, or a clock that is no number, shows the new design at once.
    #[test]
    fn no_motion_or_a_bad_clock_shows_the_design_at_once() {
        assert_eq!(veil(&mut fresh(), 1.0, 0.0), None);
        assert_eq!(veil(&mut fresh(), 1.0, f32::NAN), None);
        assert_eq!(veil(&mut fresh(), f64::NAN, SECONDS), None);
        assert_eq!(veil(&mut fresh(), f64::INFINITY, SECONDS), None);
    }

    /// A clock that goes back never leaves the view veiled: the fade begins again from there.
    #[test]
    fn a_clock_going_back_restarts_the_fade() {
        let mut fade = fresh();
        veil(&mut fade, 10.0, SECONDS);
        assert_eq!(veil(&mut fade, 5.0, SECONDS), Some(1.0));
        assert_eq!(veil(&mut fade, 5.0 + f64::from(SECONDS), SECONDS), None);
    }
}
