//! Pixel steps scheduled by Classic's `moveTo`.

// Classic takes a fractional pixel on reciprocal/modulo ticks. It does not
// accumulate the remainder. For example, 0.3 moves every third tick.
fn fractional_pixel_due(magnitude: f64, tick: u64) -> bool {
    let fraction = magnitude.fract();
    if fraction > 0.0 {
        let period = (1.0 / fraction).round_ties_even() as u64;
        tick.is_multiple_of(period)
    } else {
        false
    }
}

pub(crate) fn displacement(velocity: f64, tick: u64) -> i32 {
    let magnitude = velocity.abs();
    let pixels = magnitude.floor() as i32 + i32::from(fractional_pixel_due(magnitude, tick));
    pixels * if velocity < 0.0 { -1 } else { 1 }
}

// Moving solids keep the scheduled distance in f64, including signed zero.
pub(crate) fn scheduled_delta(speed: f64, tick: u64) -> f64 {
    let magnitude = speed.abs();
    let extra = if fractional_pixel_due(magnitude, tick) {
        1.0
    } else {
        0.0
    };
    (magnitude.floor() + extra) * speed.signum()
}
