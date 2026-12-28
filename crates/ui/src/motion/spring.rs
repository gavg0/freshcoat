/// A damped spring, stepped with its exact solution: the length of a step changes nothing about the way.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub at: f32,
    pub speed: f32,
    pub to: f32,
    pub response: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(at: f32, response: f32, damping: f32) -> Self {
        Self { at, speed: 0.0, to: at, response, damping }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        if dt <= 0.0 {
            return self.at;
        }
        let omega = std::f32::consts::TAU / self.response.max(1e-3);
        let (zeta, x, v) = (self.damping, self.at - self.to, self.speed);
        let (x, v) = if zeta >= 1.0 {
            let e = (-omega * dt).exp();
            let b = v + omega * x;
            (e * (x + b * dt), e * (v - omega * b * dt))
        } else {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let e = (-zeta * omega * dt).exp();
            let (s, c) = (wd * dt).sin_cos();
            let b = (v + zeta * omega * x) / wd;
            (e * (x * c + b * s), e * (v * c - (x * wd + zeta * omega * b) * s))
        };
        (self.at, self.speed) = (self.to + x, v);
        self.at
    }

    pub fn resting(&self, within: f32) -> bool {
        (self.at - self.to).abs() < within && self.speed.abs() < within * 12.0
    }

    pub fn snap(&mut self, to: f32) {
        (self.at, self.to, self.speed) = (to, to, 0.0);
    }

    /// One step of a spring that comes to rest. Whether it still moves.
    pub fn settle(&mut self, dt: f32, within: f32) -> bool {
        if self.at == self.to && self.speed == 0.0 {
            return false;
        }
        self.step(dt);
        if self.resting(within) {
            self.snap(self.to);
        }
        true
    }
}
