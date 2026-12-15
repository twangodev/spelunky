// Successful finite x87 arithmetic value/rounding information, not VM status.
// Each exact integer/rational operation is rounded ONCE at explicit PC/RC.
// A later register/QWORD store cannot recover this operation's inexact tail.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ext80Precision {
    Pc53,
    Pc64,
}
impl Ext80Precision {
    fn bits(self) -> u32 {
        match self {
            Self::Pc53 => 53,
            Self::Pc64 => 64,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ext80Rounding {
    NearestEven,
    Down,
    Up,
    ToZero,
}

impl Ext80Rounding {
    fn round_inexact(self, negative: bool, half: Ordering, odd: bool) -> bool {
        match self {
            Self::NearestEven => nearest_even_increment(half, odd),
            Self::Down => negative,
            Self::Up => !negative,
            Self::ToZero => false,
        }
    }
}

fn checked_ext80(
    value: F128,
    top_range: std::ops::RangeInclusive<i32>,
) -> Result<Number, ArithmeticError> {
    let n = value.number()?;
    if n.significand != 0 {
        let top = n.exponent + 127 - n.significand.leading_zeros() as i32;
        if !top_range.contains(&top) {
            return Err(ArithmeticError::ExponentDomain);
        }
        if to_ext80_nearest_info(value)?.inexact {
            return Err(ArithmeticError::UnsupportedEncoding);
        }
    }
    Ok(n)
}

// Bounding operand exponents to ±8190 keeps products and ratios normal in Ext80.
fn arithmetic_info_operand(value: F128) -> Result<Number, ArithmeticError> {
    checked_ext80(value, -8190..=8190)
}

fn arithmetic_info_result(rounded: Rounded<F128>) -> Result<Rounded<F128>, ArithmeticError> {
    checked_ext80(rounded.value, -16382..=16383)?;
    Ok(rounded)
}

fn arithmetic_info_quantize(
    negative: bool,
    magnitude: BigUint,
    exponent: i32,
    precision: Ext80Precision,
    mode: Ext80Rounding,
) -> Result<Rounded<F128>, ArithmeticError> {
    let quantum = if magnitude == BigUint::ZERO {
        MIN_QUAD_QUANTUM
    } else {
        exponent + magnitude.bits() as i32 - precision.bits() as i32
    };
    if quantum < MIN_QUAD_QUANTUM {
        return Err(ArithmeticError::ExponentDomain);
    }
    let shift = quantum - exponent;
    let q = if magnitude == BigUint::ZERO {
        Quantized {
            magnitude: 0,
            exponent: quantum,
            inexact: false,
            incremented: false,
        }
    } else if shift <= 0 {
        Quantized {
            magnitude: to_u128(magnitude << (-shift) as u32)?,
            exponent: quantum,
            inexact: false,
            incremented: false,
        }
    } else {
        let shift = shift as u64;
        let mut integer = &magnitude >> shift;
        let inexact = any_below(&magnitude, shift);
        let half_order = if !magnitude.bit(shift - 1) {
            Ordering::Less
        } else if any_below(&magnitude, shift - 1) {
            Ordering::Greater
        } else {
            Ordering::Equal
        };
        let incremented = inexact && mode.round_inexact(negative, half_order, integer.bit(0));
        if incremented {
            integer += 1u32;
        }
        Quantized {
            magnitude: to_u128(integer)?,
            exponent: quantum,
            inexact,
            incremented,
        }
    };
    arithmetic_info_result(pack_quad(negative, q)?)
}

/// `inexact` reports this addition's discarded nonzero exact tail.
/// `magnitude_rounded_up` reports incrementing the truncated magnitude, including
/// negative results. Neither field is a sticky flag, full C1 status or FSTP flag.
pub fn ext80_add_info(
    a: F128,
    b: F128,
    precision: Ext80Precision,
    mode: Ext80Rounding,
) -> Result<Rounded<F128>, ArithmeticError> {
    let a = arithmetic_info_operand(a)?;
    let b = arithmetic_info_operand(b)?;
    let (negative, magnitude, exponent) = exact_sum(a, b, mode == Ext80Rounding::Down)?;
    arithmetic_info_quantize(negative, magnitude, exponent, precision, mode)
}
pub fn ext80_sub_info(
    a: F128,
    b: F128,
    precision: Ext80Precision,
    mode: Ext80Rounding,
) -> Result<Rounded<F128>, ArithmeticError> {
    ext80_add_info(a, b.neg(), precision, mode)
}
pub fn ext80_mul_info(
    a: F128,
    b: F128,
    precision: Ext80Precision,
    mode: Ext80Rounding,
) -> Result<Rounded<F128>, ArithmeticError> {
    let a = arithmetic_info_operand(a)?;
    let b = arithmetic_info_operand(b)?;
    arithmetic_info_quantize(
        a.negative ^ b.negative,
        BigUint::from(a.significand) * b.significand,
        a.exponent + b.exponent,
        precision,
        mode,
    )
}
pub fn ext80_div_info(
    a: F128,
    b: F128,
    precision: Ext80Precision,
    mode: Ext80Rounding,
) -> Result<Rounded<F128>, ArithmeticError> {
    let a = arithmetic_info_operand(a)?;
    let b = arithmetic_info_operand(b)?;
    let rounded = rounded_division(a, b, precision.bits(), |half, odd| {
        mode.round_inexact(a.negative ^ b.negative, half, odd)
    })?;
    arithmetic_info_result(rounded)
}

#[cfg(test)]
#[path = "finite_pc64_arithmetic_info_tests.rs"]
mod arithmetic_info_tests;
