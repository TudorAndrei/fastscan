use scanner_core::Quadrilateral;

/// Exponential moving average over corners from consecutive video frames.
///
/// A large jump, such as the camera moving to another document, resets the
/// filter so the overlay does not lag behind.
#[derive(Debug, Clone, PartialEq)]
pub struct CornerSmoother {
    alpha: f32,
    reset_distance: f32,
    state: Option<Quadrilateral>,
}

impl CornerSmoother {
    /// Default weight of the newest frame.
    pub const DEFAULT_ALPHA: f32 = 0.4;

    /// Creates a smoother.
    ///
    /// `alpha` is the weight of the newest frame and is clamped to
    /// `0.0..=1.0`. A corner jump larger than `reset_distance` pixels restarts
    /// the average.
    #[must_use]
    pub const fn new(alpha: f32, reset_distance: f32) -> Self {
        Self {
            alpha: alpha.clamp(0.0, 1.0),
            reset_distance,
            state: None,
        }
    }

    /// Returns this smoother seeded with `state`, keeping its parameters.
    #[must_use]
    pub const fn with_state(mut self, state: Option<Quadrilateral>) -> Self {
        self.state = state;
        self
    }

    /// Adds a new observation and returns the smoothed corners.
    pub fn update(&mut self, corners: Quadrilateral) -> Quadrilateral {
        let next = match self.state {
            Some(prev) if prev.max_corner_distance(&corners) <= self.reset_distance => {
                prev.lerp(&corners, self.alpha)
            }
            _ => corners,
        };
        self.state = Some(next);
        next
    }

    /// Returns the current smoothed corners, if any.
    #[must_use]
    pub const fn current(&self) -> Option<Quadrilateral> {
        self.state
    }

    /// Clears the history, for example when no document is visible.
    pub const fn reset(&mut self) {
        self.state = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converges_toward_new_position() {
        let mut s = CornerSmoother::new(0.5, 100.0);
        let a = Quadrilateral::full_frame(100.0, 100.0);
        let b = a.scaled(1.1, 1.1);
        s.update(a);
        let mid = s.update(b);
        assert!((mid.bottom_right.x - 105.0).abs() < 1e-3);
    }

    #[test]
    fn large_jump_resets() {
        let mut s = CornerSmoother::new(0.5, 5.0);
        s.update(Quadrilateral::full_frame(100.0, 100.0));
        let far = Quadrilateral::full_frame(300.0, 300.0);
        assert_eq!(s.update(far), far);
    }
}
