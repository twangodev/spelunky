use super::*;

pub(super) type StoreCase<Bits> = (&'static str, F128, [(Bits, u16); ROUNDING_MODES.len()]);

pub(super) fn status_bits<T>(result: StoreRounded<T>) -> u16 {
    [
        result.inexact,
        result.magnitude_rounded_up,
        result.precision_inexact,
        result.precision_magnitude_rounded_up,
        result.overflow,
        result.overflow_to_infinity,
        result.tiny_before_rounding,
        result.tiny_after_precision_rounding,
        result.tiny_after_rounding,
        result.rounded_to_normal,
        result.invalid,
        result.masked_underflow(),
        result.unmasked_underflow(),
    ]
    .into_iter()
    .enumerate()
    .fold(0, |bits, (index, set)| bits | (u16::from(set) << index))
}

pub(super) fn check_store_cases<T: Copy + std::fmt::Debug + Eq>(
    cases: &[StoreCase<T>],
    store: fn(F128, Ext80Rounding) -> Result<StoreRounded<T>, ArithmeticError>,
) {
    for &(label, input, expected) in cases {
        for (mode, facts) in ROUNDING_MODES.into_iter().zip(expected) {
            let result = store(input, mode)
                .unwrap_or_else(|error| panic!("{label} {input:?} {mode:?}: {error:?}"));
            assert_eq!(
                (result.value, status_bits(result)),
                facts,
                "{label} {input:?} {mode:?}"
            );
            assert_eq!(
                result.input_class,
                if input.is_zero() {
                    StoreInputClass::Zero
                } else {
                    StoreInputClass::Finite
                },
                "{label} {input:?} {mode:?}"
            );
        }
    }
}
