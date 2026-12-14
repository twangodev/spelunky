//! Integer-only standalone x87 `FSIN`/`FCOS` profile used by the classic
//! collision sampler.
//!
//! This is a semantic port of the Bochs post-3.1 standalone transcendental
//! path represented by `bochs/cpu/fpu/fsincos.cc` and the generated
//! `fsincos_constants.h` snapshot through 2026-09-30. The profile uses the
//! legacy 66-bit Pi/2 reduction constant, the standalone FSIN/FCOS polynomial
//! paths, Bochs' 67-bit chopped intermediates, and its 113-bit-to-64-bit
//! nearest-even closing round. It is intentionally narrower than a complete
//! x87 emulator: finite normal inputs in the source sampler's +/-360-degree
//! range are supported; status flags and exception behavior are not.
//!
//! The arithmetic and coefficient provenance, including their license terms,
//! is isolated in this directory. This profile is deterministic across Rust
//! targets, but it does not promise identical last bits on every physical x87
//! implementation.

use crate::finite_pc64::{self as f, ArithmeticError, Ext80, F128};

#[cfg(test)]
pub(crate) const PROFILE_ID: &str = "BochsPost31StandaloneFSIN_FCOS_2026_09_30_v1";

// x87's legacy 66-bit Pi/2 approximation, represented as a 128-bit fixed-point
// fraction in [1, 2), as in Bochs fpu_constant.h (without BETTER_THAN_PENTIUM).
const PI2_FIXED: u128 = (0xc90f_daa2_2168_c234_u128 << 64) | 0xc000_0000_0000_0000_u128;

const ONE: F128 = F128::from_words(0x3fff_0000_0000_0000, 0);

const A: [F128; 6] = [
    F128::from_words(0xbffc_5555_5555_5555, 0x5555_4000_0000_0000),
    F128::from_words(0x3ff8_1111_1111_1111, 0x0f8d_4000_0000_0000),
    F128::from_words(0xbff2_a01a_01a0_19dc, 0xf1dd_0000_0000_0000),
    F128::from_words(0x3fec_71de_3a53_d425, 0x5b5c_0000_0000_0000),
    F128::from_words(0xbfe5_ae64_448b_be81, 0x4cbc_0000_0000_0000),
    F128::from_words(0x3fde_60c0_fc09_8535, 0x7936_0000_0000_0000),
];

const B: [F128; 6] = [
    F128::from_words(0xbffd_ffff_ffff_ffff, 0xffff_8000_0000_0000),
    F128::from_words(0x3ffa_5555_5555_5555, 0x509d_c000_0000_0000),
    F128::from_words(0xbff5_6c16_c16c_1686, 0x286e_8000_0000_0000),
    F128::from_words(0x3fef_a01a_019d_6d56, 0x7cb3_c000_0000_0000),
    F128::from_words(0xbfe9_27e4_ebd8_7d4d, 0x24c0_0000_0000_0000),
    F128::from_words(0x3fe2_1e93_c920_d453, 0x06be_0000_0000_0000),
];

const U: [F128; 4] = [
    F128::from_words(0xbffc_5555_5555_5555, 0x5511_4000_0000_0000),
    F128::from_words(0x3ff8_1111_1111_10e8, 0xff6d_8000_0000_0000),
    F128::from_words(0xbff2_a01a_0182_c811, 0x3a6b_8000_0000_0000),
    F128::from_words(0x3fec_71d5_c5b9_83cc, 0x8490_0000_0000_0000),
];

const V: [F128; 4] = [
    F128::from_words(0xbffd_ffff_ffff_ffff, 0xfe8a_0000_0000_0000),
    F128::from_words(0x3ffa_5555_5555_54e7, 0x3eb9_8000_0000_0000),
    F128::from_words(0xbff5_6c16_c143_cc6c, 0xb9c4_c000_0000_0000),
    F128::from_words(0x3fef_a00e_6235_5b8e, 0xffc4_0000_0000_0000),
];

const SIN_C: [F128; 8] = [
    F128::from_words(0x3ffe_110d_0c4b_69c3, 0xb764_8000_0000_0000),
    F128::from_words(0x3ffe_44eb_381c_f386, 0xab04_c000_0000_0000),
    F128::from_words(0x3ffe_73b7_680d_ea57, 0x7dbb_8000_0000_0000),
    F128::from_words(0x3ffe_9cb6_a9bb_ce64, 0xad61_8000_0000_0000),
    F128::from_words(0x3ffd_1c37_d64c_6b87, 0x6518_0000_0000_0000),
    F128::from_words(0x3ffd_591b_c9fa_2f59, 0x72f9_0000_0000_0000),
    F128::from_words(0x3ffd_94a6_be9f_546c, 0x4a58_c000_0000_0000),
    F128::from_words(0x3ffd_ce9d_2e3d_4a51, 0xeda0_8000_0000_0000),
];

const COS_C: [F128; 8] = [
    F128::from_words(0x3ffe_b11d_0416_2a4c, 0x623b_c000_0000_0000),
    F128::from_words(0x3ffe_8bb1_05a5_dc90, 0x0619_0000_0000_0000),
    F128::from_words(0x3ffe_6018_526f_563d, 0xf51b_4000_0000_0000),
    F128::from_words(0x3ffe_2f01_1326_420e, 0x431c_8000_0000_0000),
    F128::from_words(0x3ffe_ebe2_14f7_6efa, 0x7bf4_0000_0000_0000),
    F128::from_words(0x3ffe_e20b_f49a_cd6c, 0x0f4d_0000_0000_0000),
    F128::from_words(0x3ffe_d653_f073_e403, 0xfa27_8000_0000_0000),
    F128::from_words(0x3ffe_c8c5_bf8c_e1a8, 0x4356_8000_0000_0000),
];

#[derive(Clone, Copy)]
struct Reduced {
    absolute: F128,
    negative: bool,
    quadrant: u8,
}

/// Return the standalone x87 `FSIN`/`FCOS` pair for an exact binary80 angle,
/// then model the source's separate stores to IEEE binary64 QWORDs.
pub(crate) fn qword_sin_cos(radians: F128) -> Result<(f64, f64), ArithmeticError> {
    let mut input = f::to_ext80_nearest(radians)?;
    let exponent = i32::from(input.sign_exp & 0x7fff);
    // The source negates the angle for FSIN. FCOS is even.
    input.sign_exp ^= 0x8000;
    if exponent < 16_383 - 68 {
        // Retain the standalone profile's normalization for extended subnormals.
        if exponent == 0 && input.significand != 0 {
            let shift = input.significand.leading_zeros();
            input.significand <<= shift;
            input.sign_exp |= (1 - shift as i32) as u16;
        }
        return Ok((f::to_f64_nearest(f::from_ext80(input)?)?, 1.0));
    }

    let reduced = reduce(input.significand, exponent)?;
    let (sine, cosine) = reduced_sin_cos(reduced.absolute)?;
    // Both rounding modes are symmetric, so signs can follow the two stores.
    let sine = if reduced.negative { -sine } else { sine };
    let (sine, cosine) = match reduced.quadrant {
        0 => (sine, cosine),
        1 => (cosine, -sine),
        2 => (-sine, -cosine),
        _ => (-cosine, sine),
    };
    let sine = if input.sign_exp >> 15 != 0 {
        -sine
    } else {
        sine
    };
    Ok((sine, cosine))
}

fn reduce(significand: u64, exponent: i32) -> Result<Reduced, ArithmeticError> {
    let exponent_delta = exponent - 16_383;
    if exponent_delta < -1 {
        let angle = f::from_ext80(Ext80 {
            sign_exp: exponent as u16,
            significand,
        })?;
        return Ok(Reduced {
            absolute: angle,
            negative: false,
            quadrant: 0,
        });
    }

    if exponent_delta > 2 {
        return Err(ArithmeticError::ExponentDomain);
    }
    // Cancelling the shared zero bits bounds the numerator to 68 bits.
    const SHARED_ZERO_BITS: u32 = PI2_FIXED.trailing_zeros();
    const DIVISOR: u128 = PI2_FIXED >> SHARED_ZERO_BITS;
    let numerator = u128::from(significand) << ((exponent_delta + 64) as u32 - SHARED_ZERO_BITS);
    let mut quadrant = (numerator / DIVISOR) as u8;
    let mut remainder = (numerator % DIVISOR) << SHARED_ZERO_BITS;
    let pi4_fixed = PI2_FIXED >> 1;
    let mut negative_remainder = false;
    if remainder > pi4_fixed {
        remainder = PI2_FIXED - remainder;
        negative_remainder = true;
        quadrant = quadrant.wrapping_add(1);
    }
    let absolute = f::from_scaled_u128(false, remainder, -127)?;
    Ok(Reduced {
        absolute,
        negative: negative_remainder,
        quadrant: quadrant & 3,
    })
}

fn reduced_sin_cos(angle: F128) -> Result<(f64, f64), ArithmeticError> {
    let exponent = (angle.hi >> 48) & 0x7fff;
    let (sine, cosine) = if exponent >= 16_383 - 2 {
        interpolate(angle)?
    } else {
        small_angle(angle)?
    };
    let store = |value| f::to_f64_nearest(f::from_ext80(f::to_ext80_nearest(value)?)?);
    Ok((store(sine)?, store(cosine)?))
}

fn horner<const N: usize>(
    x: F128,
    leading: F128,
    lower: [F128; N],
) -> Result<F128, ArithmeticError> {
    lower.into_iter().try_fold(leading, |sum, coefficient| {
        f::add64_ne(f::mul67_chop(x, sum)?, coefficient)
    })
}

fn small_angle(x: F128) -> Result<(F128, F128), ArithmeticError> {
    let square = f::mul_e67(x, x)?;
    let fourth = f::mul_e67(square, square)?;
    let split = |[c0, c1, c2, c3, c4, c5]: [F128; 6]| -> Result<_, ArithmeticError> {
        let odd = horner(fourth, c4, [c2, c0])?;
        let even = horner(fourth, c5, [c3, c1])?;
        Ok((f::mul67_chop(square, odd)?, f::mul67_chop(fourth, even)?))
    };
    let (p, q) = split(A)?;
    let sine_tail = f::mul67_chop(x, f::add64_ne(p, q)?)?;
    let (p, q) = split(B)?;
    let cosine_tail = f::add67_chop(p, q)?;
    Ok((
        f::add113_nearest(x, sine_tail)?,
        f::add113_nearest(ONE, cosine_tail)?,
    ))
}

fn interpolate(angle: F128) -> Result<(F128, F128), ArithmeticError> {
    // The low exponent bit and top two fraction bits select the interval.
    let interval = angle.hi >> 46;
    let index = (interval & 7) as usize;
    let center = F128::from_words((interval << 46) | (1 << 45), 0);
    let sine = SIN_C[index];
    let cosine = COS_C[index];
    let delta = f::add67_chop(angle, center.neg())?;
    let square = f::mul67_chop(delta, delta)?;
    let p = horner(square, U[3], [U[2], U[1], U[0]])?;
    let p = f::mul67_chop(square, p)?;
    let sin_delta = f::add64_ne(delta, f::mul67_chop(p, delta)?)?;
    let q = horner(square, V[3], [V[2], V[1], V[0]])?;
    let cos_delta_minus_one = f::mul64_ne(square, q)?;

    let finish = |head, s, c| {
        let tail = f::add67_chop(f::mul67_chop(sine, s)?, f::mul67_chop(cosine, c)?)?;
        f::add113_nearest(head, tail)
    };
    Ok((
        finish(sine, cos_delta_minus_one, sin_delta)?,
        finish(cosine, sin_delta.neg(), cos_delta_minus_one)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radians_from_degrees(degrees: f64) -> F128 {
        let degrees = f::from_f64(degrees).unwrap();
        let pi = f::from_ext80(Ext80 {
            sign_exp: 0x4000,
            significand: 0xc90f_daa2_2168_c235,
        })
        .unwrap();
        let product = f::mul64_ne(degrees, pi).unwrap();
        f::div64_ne(product, f::from_f64(180.0).unwrap()).unwrap()
    }

    #[test]
    fn standalone_profile_matches_the_measured_rotated_drip_sine() {
        assert_eq!(PROFILE_ID, "BochsPost31StandaloneFSIN_FCOS_2026_09_30_v1");
        let (sine, cosine) = qword_sin_cos(radians_from_degrees(35.9437)).unwrap();
        assert_eq!(sine.to_bits(), 0xbfe2_c89f_471e_63fc);
        assert_eq!(cosine.to_bits(), 0x3fe9_e832_0a43_2f5e);
    }

    #[test]
    fn standalone_profile_matches_native_quadrant_and_near_quadrant_vectors() {
        let vectors = [
            (90.0, 0xbff0_0000_0000_0000, 0xbbe0_0000_0000_0000),
            (
                f64::from_bits(90.0_f64.to_bits() + 1),
                0xbff0_0000_0000_0000,
                0xbcb1_e080_0000_0000,
            ),
            (
                f64::from_bits(90.0_f64.to_bits() - 1),
                0xbff0_0000_0000_0000,
                0x3cb1_dd80_0000_0000,
            ),
            (180.0, 0x3bf0_0000_0000_0000, 0xbff0_0000_0000_0000),
            (-180.0, 0xbbf0_0000_0000_0000, 0xbff0_0000_0000_0000),
            (
                216.86989764584402,
                0x3fe3_3333_3333_3333,
                0xbfe9_9999_9999_999a,
            ),
            (-35.9437, 0x3fe2_c89f_471e_63fc, 0x3fe9_e832_0a43_2f5e),
            (
                359.99999999999994,
                0x3cd1_dd80_0000_0000,
                0x3ff0_0000_0000_0000,
            ),
        ];
        for (degrees, expected_sine, expected_cosine) in vectors {
            let (sine, cosine) = qword_sin_cos(radians_from_degrees(degrees)).unwrap();
            assert_eq!(sine.to_bits(), expected_sine, "{degrees} degrees FSIN");
            assert_eq!(cosine.to_bits(), expected_cosine, "{degrees} degrees FCOS");
        }
    }

    #[test]
    fn standalone_profile_preserves_fsin_negative_zero() {
        let (sine, cosine) = qword_sin_cos(radians_from_degrees(0.0)).unwrap();
        assert_eq!(sine.to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(cosine.to_bits(), 0x3ff0_0000_0000_0000);
    }
}
