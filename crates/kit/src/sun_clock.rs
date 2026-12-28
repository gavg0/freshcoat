use crate::{
    Date, adding,
    collection::{Anchor, LightStart, SunLight},
    seconds_between,
    state::Place,
};
use jiff::tz::TimeZone;
use std::fs;

/// Sunrise, solar noon and sunset for a place, computed here (NOAA's formulas, good to about a minute).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SunDay {
    pub sunrise: Date,
    pub noon: Date,
    pub sunset: Date,
}

impl SunDay {
    /// Where the sun doesn't rise or set that day, sunrise and sunset sit close to noon or midnight.
    pub fn new(day: Date, place: &Place, zone: &TimeZone) -> Self {
        let middle = adding(start_of_day(day, zone), 43_200.0);
        let century = (seconds_between(Date::UNIX_EPOCH, middle) / 86_400.0 + 2_440_587.5 - 2_451_545.0) / 36_525.0;
        let rad = f64::to_radians;
        let mean_longitude = (280.46646 + century * (36000.76983 + century * 0.0003032)) % 360.0;
        let anomaly = 357.52911 + century * (35999.05029 - 0.0001537 * century);
        let eccentricity = 0.016708634 - century * (0.000042037 + 0.0000001267 * century);
        let center = rad(anomaly).sin() * (1.914602 - century * (0.004817 + 0.000014 * century))
            + rad(2.0 * anomaly).sin() * (0.019993 - 0.000101 * century)
            + rad(3.0 * anomaly).sin() * 0.000289;
        let node = rad(125.04 - 1934.136 * century);
        let longitude = mean_longitude + center - 0.00569 - 0.00478 * node.sin();
        let seconds = 21.448 - century * (46.815 + century * (0.00059 - century * 0.001813));
        let tilt = 23.0 + (26.0 + seconds / 60.0) / 60.0 + 0.00256 * node.cos();
        let declination = (rad(tilt).sin() * rad(longitude).sin()).asin().to_degrees();
        let y = rad(tilt / 2.0).tan().powi(2);
        let equation = 4.0
            * (y * (2.0 * rad(mean_longitude)).sin() - 2.0 * eccentricity * rad(anomaly).sin()
                + 4.0 * eccentricity * y * rad(anomaly).sin() * (2.0 * rad(mean_longitude)).cos()
                - 0.5 * y * y * (4.0 * rad(mean_longitude)).sin()
                - 1.25 * eccentricity * eccentricity * (2.0 * rad(anomaly)).sin())
            .to_degrees();
        let latitude = place.latitude.clamp(-89.8, 89.8);
        let cosine = rad(90.833).cos() / (rad(latitude).cos() * rad(declination).cos()) - rad(latitude).tan() * rad(declination).tan();
        let half = cosine.clamp(-0.99, 0.99).acos().to_degrees() * 4.0 * 60.0;
        // Minutes after midnight UTC on the local calendar day.
        let date = middle.to_zoned_datetime(zone.clone()).date();
        let midnight = date.to_zoned_datetime(TimeZone::UTC).map_or(middle, |zoned| zoned.timestamp());
        // Near the date line the zone can be a day away from the longitude. Without the equation and summer time, so a place
        // half a day away from the zone keeps its side all year.
        let clock = zone.to_offset_info(middle);
        let ahead = f64::from(clock.offset().seconds()) / 60.0 - if clock.dst().is_dst() { 60.0 } else { 0.0 };
        let days = ((ahead - 4.0 * place.longitude) / 1440.0).round();
        let noon = adding(midnight, (720.0 - 4.0 * place.longitude - equation - days * 1440.0) * 60.0);
        Self { sunrise: adding(noon, -half), noon, sunset: adding(noon, half) }
    }

    pub fn date(&self, start: LightStart) -> Date {
        let base = match start.anchor {
            Anchor::Sunrise => self.sunrise,
            Anchor::Noon => self.noon,
            Anchor::Sunset => self.sunset,
        };
        adding(base, start.in_range().minutes as f64 * 60.0)
    }

    /// The nearest moment of the sun, so a handle dragged to a time follows the seasons from there.
    pub fn start(&self, at: Date, light: SunLight) -> LightStart {
        let anchor = LightStart::standard(light).anchor;
        let base = self.date(LightStart::new(anchor, 0));
        LightStart::new(anchor, (seconds_between(base, at) / 60.0).round() as i64)
    }
}

pub(crate) fn start_of_day(date: Date, zone: &TimeZone) -> Date {
    let zoned = date.to_zoned_datetime(zone.clone());
    zoned.start_of_day().map_or(date, |start| start.timestamp())
}

impl Place {
    /// The city of the Mac's time zone, from the system's zone table. No location permission needed.
    pub fn time_zone_city(zone: &TimeZone) -> Self {
        let fallback = Self::new("Greenwich", 51.48, 0.0);
        let Ok(table) = fs::read_to_string("/usr/share/zoneinfo/zone.tab") else { return fallback };
        let name = zone.iana_name().unwrap_or("GMT");
        for line in table.lines().filter(|line| !line.starts_with('#')) {
            let mut parts = line.split('\t').skip(1);
            let (Some(point), Some(found)) = (parts.next(), parts.next()) else { continue };
            if found != name {
                continue;
            }
            let Some((latitude, longitude)) = Self::coordinates(point) else { continue };
            let city = name.rsplit('/').next().unwrap_or(name).replace('_', " ");
            return Self::new(city, latitude, longitude);
        }
        // Zones without an entry (Etc/GMT+3): the middle of the zone.
        let offset = zone.to_offset(Date::now()).seconds();
        Self::new(name, 45.0, f64::from(offset) / 240.0)
    }

    /// "+5230+01322" or "+353916+1394441"
    pub fn coordinates(text: &str) -> Option<(f64, f64)> {
        let split = text.char_indices().skip(1).find(|(_, c)| matches!(c, '+' | '-'))?.0;
        let value = |part: &str, degrees: usize| -> Option<f64> {
            let digits = part.get(1..)?;
            let whole: f64 = digits.get(..degrees)?.parse().ok()?;
            let minutes: f64 = digits.get(degrees..degrees + 2)?.parse().ok()?;
            let seconds: f64 = digits.get(degrees + 2..).and_then(|rest| rest.parse().ok()).unwrap_or(0.0);
            Some((if part.starts_with('-') { -1.0 } else { 1.0 }) * (whole + minutes / 60.0 + seconds / 3600.0))
        };
        Some((value(&text[..split], 2)?, value(&text[split..], 3)?))
    }
}
