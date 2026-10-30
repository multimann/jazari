//! The sign of a classic tween's ease.

/// Converts a tween's raw XFL `acceleration` ([`MotionTween::ease`]) to the
/// Flash IDE's ease value: −100 is a full ease in (slow start), +100 a full
/// ease out.
///
/// The XFL value has the opposite sign. In the JPEXS-converted `tweens`
/// fixture, the IDE's ease −100 (a slow start in Flash 8's own SWF) is
/// written `acceleration="100"`, and the `tween-probes/ease` probe confirms
/// it for −70, −30, 30 and 70. A private Animate CC sample is consistent
/// with it (its entrance tweens are written `-100`, an ease out), though no
/// SWF made by Animate confirms it. **The one place that decides the XFL
/// ease sign**: everything that shows an ease goes through this function,
/// and so does the publisher's interpolation of motion and shape tweens
/// (`jazari-publish`, `tween::ide_ease`).
///
/// [`MotionTween::ease`]: super::MotionTween::ease
pub fn ide_ease(xfl_acceleration: f64) -> f64 {
    if xfl_acceleration.is_finite() {
        -xfl_acceleration.clamp(-100.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_xfl_sign_is_flipped() {
        assert_eq!(ide_ease(100.0), -100.0);
        assert_eq!(ide_ease(-30.0), 30.0);
        assert_eq!(ide_ease(250.0), -100.0);
        assert_eq!(ide_ease(f64::NAN), 0.0);
        assert_eq!(ide_ease(0.0), 0.0);
    }
}
