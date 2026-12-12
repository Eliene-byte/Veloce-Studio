//! Preview resolution governor.
//!
//! During playback, every frame that overruns the 33 ms budget steps the preview scale one level
//! down (1 → ½ → ¼ → ⅛) so playback stays fluid. The governor never raises the scale on its own:
//! pausing or exporting calls [`AdaptiveScale::restore_full`], which returns to native resolution.

/// Frame-time budget in milliseconds (about 30 fps).
pub const FRAME_BUDGET_MS: f64 = 33.0;

/// Preview scale levels, from native resolution down to one eighth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewScale {
    Full,
    Half,
    Quarter,
    Eighth,
}

impl PreviewScale {
    /// Linear factor applied to the sequence frame size.
    pub fn factor(self) -> f64 {
        match self {
            PreviewScale::Full => 1.0,
            PreviewScale::Half => 0.5,
            PreviewScale::Quarter => 0.25,
            PreviewScale::Eighth => 0.125,
        }
    }

    fn lower(self) -> Self {
        match self {
            PreviewScale::Full => PreviewScale::Half,
            PreviewScale::Half => PreviewScale::Quarter,
            PreviewScale::Quarter | PreviewScale::Eighth => PreviewScale::Eighth,
        }
    }
}

/// Tracks the current preview scale across playback frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdaptiveScale {
    current: PreviewScale,
}

impl Default for AdaptiveScale {
    fn default() -> Self {
        Self { current: PreviewScale::Full }
    }
}

impl AdaptiveScale {
    /// The scale to render the next frame at.
    pub fn scale(&self) -> PreviewScale {
        self.current
    }

    /// Feeds the duration of one played frame. Frames over budget step the scale down one level.
    /// Non-finite or negative durations are ignored, so a bad timer cannot change the scale.
    pub fn observe_frame(&mut self, frame_ms: f64) -> PreviewScale {
        if frame_ms.is_finite() && frame_ms >= 0.0 && frame_ms > FRAME_BUDGET_MS {
            self.current = self.current.lower();
        }
        self.current
    }

    /// Returns to native resolution. Call on pause and before export.
    pub fn restore_full(&mut self) {
        self.current = PreviewScale::Full;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_within_budget_keep_full_scale() {
        let mut s = AdaptiveScale::default();
        for _ in 0..100 {
            assert_eq!(s.observe_frame(FRAME_BUDGET_MS), PreviewScale::Full);
        }
    }

    #[test]
    fn overrun_steps_down_one_level_each_frame_and_saturates() {
        let mut s = AdaptiveScale::default();
        assert_eq!(s.observe_frame(40.0), PreviewScale::Half);
        assert_eq!(s.observe_frame(40.0), PreviewScale::Quarter);
        assert_eq!(s.observe_frame(40.0), PreviewScale::Eighth);
        assert_eq!(s.observe_frame(500.0), PreviewScale::Eighth);
    }

    #[test]
    fn non_finite_or_negative_durations_are_ignored() {
        let mut s = AdaptiveScale::default();
        s.observe_frame(f64::NAN);
        s.observe_frame(f64::INFINITY);
        s.observe_frame(-50.0);
        assert_eq!(s.scale(), PreviewScale::Full);
    }

    #[test]
    fn restore_full_returns_to_native_resolution() {
        let mut s = AdaptiveScale::default();
        s.observe_frame(100.0);
        s.restore_full();
        assert_eq!(s.scale(), PreviewScale::Full);
        assert!((s.scale().factor() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn factors_match_levels() {
        assert_eq!(PreviewScale::Half.factor(), 0.5);
        assert_eq!(PreviewScale::Quarter.factor(), 0.25);
        assert_eq!(PreviewScale::Eighth.factor(), 0.125);
    }
}
