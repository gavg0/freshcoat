use freshcoat_kit::RGB;

/// Hue, saturation and brightness, 0…1. Kept while you drag, because grey and black have no hue to read back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HSB {
    pub hue: f64,
    pub saturation: f64,
    pub brightness: f64,
}

impl From<RGB> for HSB {
    fn from(color: RGB) -> Self {
        let [r, g, b] = [color.r, color.g, color.b].map(f64::from);
        let high = r.max(g).max(b);
        let span = high - r.min(g).min(b);
        let saturation = if high == 0.0 { 0.0 } else { span / high };
        if span <= 0.0 {
            return Self { hue: 0.0, saturation, brightness: high };
        }
        let sixth = if high == r {
            (g - b) / span
        } else if high == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
        Self { hue: (sixth / 6.0 + 1.0) % 1.0, saturation, brightness: high }
    }
}

impl HSB {
    /// The strongest colour of a hue.
    pub fn pure(hue: f64) -> Self {
        Self { hue, saturation: 1.0, brightness: 1.0 }
    }

    /// As a document keeps it.
    pub fn rgb(&self) -> RGB {
        let channel = |n: f64| {
            let k = (n + self.hue * 6.0) % 6.0;
            (self.brightness - self.brightness * self.saturation * k.min(4.0 - k).clamp(0.0, 1.0)) as f32
        };
        RGB::new(channel(5.0), channel(3.0), channel(1.0)).as_saved()
    }
}
