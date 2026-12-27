//! Curves and springs. Pure functions of time.

use std::f32::consts::PI;

pub fn unit(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Fast at first, then soft.
pub fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - unit(x)).powi(4)
}

/// Soft at both ends.
pub fn ease_in_out(x: f32) -> f32 {
    let x = unit(x);
    if x < 0.5 { 8.0 * x.powi(4) } else { 1.0 - (-2.0 * x + 2.0).powi(4) / 2.0 }
}

/// How far a part on a real spring has come `x` seconds after it was let go: it overshoots a little and settles at 1.
pub fn settle(x: f32, damping: f32, speed: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let ring = speed * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * speed * x).exp() * ((ring * x).cos() + damping * speed / ring * (ring * x).sin())
}

/// Time as the model lives it: it slows down after 4 s and stands still near 5.4 s, so that nothing is left to draw.
pub fn model_time(t: f32) -> f32 {
    if t < 4.0 { t } else { 4.0 + 1.4 * (1.0 - ((4.0 - t) / 1.4).exp()) }
}

/// A moment at which every model has reached its final pose.
pub const FINAL: f32 = 6.0;

/// Starts from where things are, so that it can be sent elsewhere at any moment.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub speed: f32,
    /// Seconds: how quickly it answers.
    pub response: f32,
    /// 1 arrives without going too far, less swings.
    pub damping: f32,
}

impl Spring {
    pub fn new(value: f32, response: f32) -> Spring {
        Spring { value, target: value, speed: 0.0, response, damping: 1.0 }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        const STEPS: u32 = 4;
        let (w, h) = (2.0 * PI / self.response, dt / STEPS as f32);
        for _ in 0..STEPS {
            self.speed += (-w * w * (self.value - self.target) - 2.0 * self.damping * w * self.speed) * h;
            self.value += self.speed * h;
        }
        self.value
    }

    pub fn at_rest(&self) -> bool {
        (self.value - self.target).abs() < 0.0008 && self.speed.abs() < 0.004
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_arrives_and_can_turn_back() {
        let mut s = Spring::new(0.0, 0.42);
        s.target = 1.0;
        for _ in 0..12 {
            s.step(1.0 / 60.0);
        }
        assert!(s.value > 0.3 && s.value < 1.0);
        s.target = 0.0;
        for _ in 0..90 {
            s.step(1.0 / 60.0);
        }
        assert!(s.at_rest());
    }

    #[test]
    fn a_slow_frame_does_not_blow_the_spring_up() {
        let mut s = Spring::new(0.0, 0.32);
        s.target = 1.0;
        for _ in 0..60 {
            assert!((-0.5..=1.5).contains(&s.step(0.034)));
        }
    }

    #[test]
    fn model_time_never_goes_back_and_ends() {
        let mut last = 0.0;
        for i in 0..1200 {
            let t = model_time(i as f32 / 60.0);
            assert!(t >= last && t < 5.41);
            last = t;
        }
        assert!(last > 5.39);
    }
}
