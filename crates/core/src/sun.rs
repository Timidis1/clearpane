//! Whether the sun is up, for a look that is light by day and dark by night.

/// How high the sun stands over a place, in degrees. Good to about half a degree.
fn height(utc: i64, lat: f64, lon: f64) -> f64 {
    // Days since noon of the first day of 2000.
    let d = (utc - 946_728_000) as f64 / 86400.0;
    let turn = |x: f64| x.rem_euclid(360.0).to_radians();
    let anomaly = turn(357.529 + 0.985_600_28 * d);
    let along = turn(280.459 + 0.985_647_36 * d + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin());
    let tilt = (23.439 - 0.000_000_36 * d).to_radians();
    let up = (tilt.sin() * along.sin()).asin();
    let right = (tilt.cos() * along.sin()).atan2(along.cos());
    let hour = turn(280.460_618_37 + 360.985_647_366_29 * d + lon) - right;
    let lat = lat.to_radians();
    (lat.sin() * up.sin() + lat.cos() * up.cos() * hour.cos()).asin().to_degrees()
}

/// `place`: latitude and longitude. Without one, night is from 7 in the evening to 7 in the morning.
pub fn dark(utc: i64, local: i64, place: Option<(f64, f64)>) -> bool {
    match place {
        // The upper edge, seen through the air.
        Some((lat, lon)) => height(utc, lat, lon) < -0.833,
        None => !(7..19).contains(&(local.rem_euclid(86400) / 3600)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // 21 June 2026, midnight in Greenwich.
    const JUNE: i64 = 1_782_000_000;
    const LONDON: Option<(f64, f64)> = Some((51.5, 0.0));

    #[test]
    fn the_sun_rises_when_the_almanac_says() {
        // London in June: up at 03:43, down at 20:21.
        let at = |h: i64, m: i64| dark(JUNE + h * 3600 + m * 60, 0, LONDON);
        assert!(at(3, 35) && !at(3, 51));
        assert!(!at(20, 13) && at(20, 29));
        // In December: up at 08:04, down at 15:53.
        let at = |h: i64, m: i64| dark(JUNE + 183 * 86400 + h * 3600 + m * 60, 0, LONDON);
        assert!(at(7, 56) && !at(8, 12));
        assert!(!at(15, 45) && at(16, 1));
    }
    #[test]
    fn it_does_not_set_everywhere() {
        assert!((0..24).all(|h| !dark(JUNE + h * 3600, 0, Some((78.2, 15.6)))));
        assert!((0..24).all(|h| dark(JUNE + 183 * 86400 + h * 3600, 0, Some((78.2, 15.6)))));
    }
    #[test]
    fn without_a_place_the_clock_decides() {
        let at = |h: i64| dark(0, h * 3600, None);
        assert_eq!((at(6), at(7), at(18), at(19)), (true, false, false, true));
    }
}
