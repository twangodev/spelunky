// Expected literals transcribed from independently authored Fraction oracle.
// vectors.json SHA256 2f56d88ba4209919729473c723fa48e67987809c64c017bda1f2e7b9801d625c.
use super::*;

#[derive(Clone, Copy)]
struct Expected {
    dx: f::Ext80,
    dx_squared: f::Ext80,
    dy: f::Ext80,
    dy_squared: f::Ext80,
    distance: f::Ext80,
    stored: u64,
    strict_below: bool,
}

const fn ext(sign_exp: u16, significand: u64) -> f::Ext80 {
    f::Ext80 {
        sign_exp,
        significand,
    }
}

const ZERO: f::Ext80 = ext(0, 0);
const ONE: f::Ext80 = ext(0x3fff, 0x8000000000000000);

const VECTORS: &[(&str, [u64; 4], [Expected; 2])] = &[
    (
        "origin",
        [0; 4],
        [Expected {
            dx: ZERO,
            dx_squared: ZERO,
            dy: ZERO,
            dy_squared: ZERO,
            distance: ZERO,
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "negative_zero_dx",
        [0x8000000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x8000, 0x0000000000000000),
            dx_squared: ZERO,
            dy: ZERO,
            dy_squared: ZERO,
            distance: ZERO,
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "negative_zero_query",
        [0, 0, 0x8000000000000000, 0],
        [Expected {
            dx: ZERO,
            dx_squared: ZERO,
            dy: ZERO,
            dy_squared: ZERO,
            distance: ZERO,
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "three_four",
        [0x4008000000000000, 0x4010000000000000, 0, 0],
        [Expected {
            dx: ext(0x4000, 0xc000000000000000),
            dx_squared: ext(0x4002, 0x9000000000000000),
            dy: ext(0x4001, 0x8000000000000000),
            dy_squared: ext(0x4003, 0x8000000000000000),
            distance: ext(0x4003, 0xc800000000000000),
            stored: 0x4039000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "negative_three_four",
        [0xc008000000000000, 0xc010000000000000, 0, 0],
        [Expected {
            dx: ext(0xc000, 0xc000000000000000),
            dx_squared: ext(0x4002, 0x9000000000000000),
            dy: ext(0xc001, 0x8000000000000000),
            dy_squared: ext(0x4003, 0x8000000000000000),
            distance: ext(0x4003, 0xc800000000000000),
            stored: 0x4039000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "translated_three_four",
        [
            0x4059c00000000000,
            0xc058000000000000,
            0x4059000000000000,
            0xc059000000000000,
        ],
        [Expected {
            dx: ext(0x4000, 0xc000000000000000),
            dx_squared: ext(0x4002, 0x9000000000000000),
            dy: ext(0x4001, 0x8000000000000000),
            dy_squared: ext(0x4003, 0x8000000000000000),
            distance: ext(0x4003, 0xc800000000000000),
            stored: 0x4039000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "decimal_point_one",
        [0x3fb999999999999a, 0, 0, 0],
        [
            Expected {
                dx: ext(0x3ffb, 0xccccccccccccd000),
                dx_squared: ext(0x3ff8, 0xa3d70a3d70a3e000),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x3ff8, 0xa3d70a3d70a3e000),
                stored: 0x3f847ae147ae147c,
                strict_below: true,
            },
            Expected {
                dx: ext(0x3ffb, 0xccccccccccccd000),
                dx_squared: ext(0x3ff8, 0xa3d70a3d70a3dc29),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x3ff8, 0xa3d70a3d70a3dc29),
                stored: 0x3f847ae147ae147c,
                strict_below: true,
            },
        ],
    ),
    (
        "decimal_point_one_both_axes",
        [0x3fb999999999999a, 0x3fb999999999999a, 0, 0],
        [
            Expected {
                dx: ext(0x3ffb, 0xccccccccccccd000),
                dx_squared: ext(0x3ff8, 0xa3d70a3d70a3e000),
                dy: ext(0x3ffb, 0xccccccccccccd000),
                dy_squared: ext(0x3ff8, 0xa3d70a3d70a3e000),
                distance: ext(0x3ff9, 0xa3d70a3d70a3e000),
                stored: 0x3f947ae147ae147c,
                strict_below: true,
            },
            Expected {
                dx: ext(0x3ffb, 0xccccccccccccd000),
                dx_squared: ext(0x3ff8, 0xa3d70a3d70a3dc29),
                dy: ext(0x3ffb, 0xccccccccccccd000),
                dy_squared: ext(0x3ff8, 0xa3d70a3d70a3dc29),
                distance: ext(0x3ff9, 0xa3d70a3d70a3dc29),
                stored: 0x3f947ae147ae147c,
                strict_below: true,
            },
        ],
    ),
    (
        "minimum_subnormal",
        [0x0000000000000001, 0, 0, 0],
        [Expected {
            dx: ext(0x3bcd, 0x8000000000000000),
            dx_squared: ext(0x379b, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x379b, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "negative_minimum_subnormal",
        [0x8000000000000001, 0, 0, 0],
        [Expected {
            dx: ext(0xbbcd, 0x8000000000000000),
            dx_squared: ext(0x379b, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x379b, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "two_minimum_subnormal",
        [0x0000000000000002, 0x0000000000000001, 0, 0],
        [Expected {
            dx: ext(0x3bce, 0x8000000000000000),
            dx_squared: ext(0x379d, 0x8000000000000000),
            dy: ext(0x3bcd, 0x8000000000000000),
            dy_squared: ext(0x379b, 0x8000000000000000),
            distance: ext(0x379d, 0xa000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "largest_subnormal",
        [0x000fffffffffffff, 0, 0, 0],
        [Expected {
            dx: ext(0x3c00, 0xfffffffffffff000),
            dx_squared: ext(0x3802, 0xffffffffffffe000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3802, 0xffffffffffffe000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "minimum_normal",
        [0x0010000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3c01, 0x8000000000000000),
            dx_squared: ext(0x3803, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3803, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "minimum_normal_gap",
        [0x0010000000000000, 0, 0x000fffffffffffff, 0],
        [Expected {
            dx: ext(0x3bcd, 0x8000000000000000),
            dx_squared: ext(0x379b, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x379b, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "store_exact_minimum_subnormal",
        [0x1e60000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3de6, 0x8000000000000000),
            dx_squared: ext(0x3bcd, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3bcd, 0x8000000000000000),
            stored: 0x0000000000000001,
            strict_below: true,
        }; 2],
    ),
    (
        "store_underflow_quarter_quantum",
        [0x1e50000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3de5, 0x8000000000000000),
            dx_squared: ext(0x3bcb, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3bcb, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "store_underflow_half_quantum_even",
        [0x1e50000000000000, 0x1e50000000000000, 0, 0],
        [Expected {
            dx: ext(0x3de5, 0x8000000000000000),
            dx_squared: ext(0x3bcb, 0x8000000000000000),
            dy: ext(0x3de5, 0x8000000000000000),
            dy_squared: ext(0x3bcb, 0x8000000000000000),
            distance: ext(0x3bcc, 0x8000000000000000),
            stored: 0,
            strict_below: true,
        }; 2],
    ),
    (
        "store_one_and_quarter_quantum",
        [0x1e60000000000000, 0x1e50000000000000, 0, 0],
        [Expected {
            dx: ext(0x3de6, 0x8000000000000000),
            dx_squared: ext(0x3bcd, 0x8000000000000000),
            dy: ext(0x3de5, 0x8000000000000000),
            dy_squared: ext(0x3bcb, 0x8000000000000000),
            distance: ext(0x3bcd, 0xa000000000000000),
            stored: 0x0000000000000001,
            strict_below: true,
        }; 2],
    ),
    (
        "store_two_and_quarter_quantum",
        [0x1e68000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3de6, 0xc000000000000000),
            dx_squared: ext(0x3bce, 0x9000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3bce, 0x9000000000000000),
            stored: 0x0000000000000002,
            strict_below: true,
        }; 2],
    ),
    (
        "square_minimum_normal",
        [0x2000000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3e00, 0x8000000000000000),
            dx_squared: ext(0x3c01, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3c01, 0x8000000000000000),
            stored: 0x0010000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "square_below_minimum_normal",
        [0x1ff0000000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x3dff, 0x8000000000000000),
            dx_squared: ext(0x3bff, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3bff, 0x8000000000000000),
            stored: 0x0004000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "cancellation_adjacent_above_one",
        [0x3ff0000000000001, 0, 0x3ff0000000000000, 0],
        [Expected {
            dx: ext(0x3fcb, 0x8000000000000000),
            dx_squared: ext(0x3f97, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3f97, 0x8000000000000000),
            stored: 0x3970000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "cancellation_below_one",
        [0x3ff0000000000000, 0, 0x3fefffffffffffff, 0],
        [Expected {
            dx: ext(0x3fca, 0x8000000000000000),
            dx_squared: ext(0x3f95, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x3f95, 0x8000000000000000),
            stored: 0x3950000000000000,
            strict_below: true,
        }; 2],
    ),
    (
        "subtraction_midpoint_ties_even",
        [0x3ff0000000000000, 0, 0xbca0000000000000, 0],
        [
            Expected {
                dx: ONE,
                dx_squared: ONE,
                dy: ZERO,
                dy_squared: ZERO,
                distance: ONE,
                stored: 0x3ff0000000000000,
                strict_below: true,
            },
            Expected {
                dx: ext(0x3fff, 0x8000000000000400),
                dx_squared: ext(0x3fff, 0x8000000000000800),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x3fff, 0x8000000000000800),
                stored: 0x3ff0000000000001,
                strict_below: true,
            },
        ],
    ),
    (
        "subtraction_midpoint_ties_odd",
        [0x3ff0000000000001, 0, 0xbca0000000000000, 0],
        [
            Expected {
                dx: ext(0x3fff, 0x8000000000001000),
                dx_squared: ext(0x3fff, 0x8000000000002000),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x3fff, 0x8000000000002000),
                stored: 0x3ff0000000000004,
                strict_below: true,
            },
            Expected {
                dx: ext(0x3fff, 0x8000000000000c00),
                dx_squared: ext(0x3fff, 0x8000000000001800),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x3fff, 0x8000000000001800),
                stored: 0x3ff0000000000003,
                strict_below: true,
            },
        ],
    ),
    (
        "distance_sum_quarter_ulp",
        [0x3ff0000000000000, 0x3e40000000000000, 0, 0],
        [
            Expected {
                dx: ONE,
                dx_squared: ONE,
                dy: ext(0x3fe4, 0x8000000000000000),
                dy_squared: ext(0x3fc9, 0x8000000000000000),
                distance: ONE,
                stored: 0x3ff0000000000000,
                strict_below: true,
            },
            Expected {
                dx: ONE,
                dx_squared: ONE,
                dy: ext(0x3fe4, 0x8000000000000000),
                dy_squared: ext(0x3fc9, 0x8000000000000000),
                distance: ext(0x3fff, 0x8000000000000200),
                stored: 0x3ff0000000000000,
                strict_below: true,
            },
        ],
    ),
    (
        "distance_sum_exact_ulp",
        [0x3ff0000000000000, 0x3e50000000000000, 0, 0],
        [Expected {
            dx: ONE,
            dx_squared: ONE,
            dy: ext(0x3fe5, 0x8000000000000000),
            dy_squared: ext(0x3fcb, 0x8000000000000000),
            distance: ext(0x3fff, 0x8000000000000800),
            stored: 0x3ff0000000000001,
            strict_below: true,
        }; 2],
    ),
    (
        "distance_sum_nine_sixteenths_ulp",
        [0x3ff0000000000000, 0x3e48000000000000, 0, 0],
        [
            Expected {
                dx: ONE,
                dx_squared: ONE,
                dy: ext(0x3fe4, 0xc000000000000000),
                dy_squared: ext(0x3fca, 0x9000000000000000),
                distance: ext(0x3fff, 0x8000000000000800),
                stored: 0x3ff0000000000001,
                strict_below: true,
            },
            Expected {
                dx: ONE,
                dx_squared: ONE,
                dy: ext(0x3fe4, 0xc000000000000000),
                dy_squared: ext(0x3fca, 0x9000000000000000),
                distance: ext(0x3fff, 0x8000000000000480),
                stored: 0x3ff0000000000001,
                strict_below: true,
            },
        ],
    ),
    (
        "initial_cap_equal",
        [0x40f86a0000000000, 0, 0, 0],
        [Expected {
            dx: ext(0x400f, 0xc350000000000000),
            dx_squared: ext(0x4020, 0x9502f90000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x4020, 0x9502f90000000000),
            stored: 0x4202a05f20000000,
            strict_below: false,
        }; 2],
    ),
    (
        "initial_cap_below",
        [0x40f869ffffffffff, 0, 0, 0],
        [
            Expected {
                dx: ext(0x400f, 0xc34ffffffffff800),
                dx_squared: ext(0x4020, 0x9502f8fffffff000),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x4020, 0x9502f8fffffff000),
                stored: 0x4202a05f1ffffffe,
                strict_below: true,
            },
            Expected {
                dx: ext(0x400f, 0xc34ffffffffff800),
                dx_squared: ext(0x4020, 0x9502f8fffffff3cb),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x4020, 0x9502f8fffffff3cb),
                stored: 0x4202a05f1ffffffe,
                strict_below: true,
            },
        ],
    ),
    (
        "initial_cap_above",
        [0x40f86a0000000001, 0, 0, 0],
        [
            Expected {
                dx: ext(0x400f, 0xc350000000000800),
                dx_squared: ext(0x4020, 0x9502f90000001000),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x4020, 0x9502f90000001000),
                stored: 0x4202a05f20000002,
                strict_below: false,
            },
            Expected {
                dx: ext(0x400f, 0xc350000000000800),
                dx_squared: ext(0x4020, 0x9502f90000000c35),
                dy: ZERO,
                dy_squared: ZERO,
                distance: ext(0x4020, 0x9502f90000000c35),
                stored: 0x4202a05f20000002,
                strict_below: false,
            },
        ],
    ),
    (
        "maximum_finite",
        [0x7fefffffffffffff, 0, 0, 0],
        [Expected {
            dx: ext(0x43fe, 0xfffffffffffff800),
            dx_squared: ext(0x47fe, 0xfffffffffffff000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x47fe, 0xfffffffffffff000),
            stored: 0x7ff0000000000000,
            strict_below: false,
        }; 2],
    ),
    (
        "maximum_opposite_subtract",
        [0x7fefffffffffffff, 0, 0xffefffffffffffff, 0],
        [Expected {
            dx: ext(0x43ff, 0xfffffffffffff800),
            dx_squared: ext(0x4800, 0xfffffffffffff000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x4800, 0xfffffffffffff000),
            stored: 0x7ff0000000000000,
            strict_below: false,
        }; 2],
    ),
    (
        "maximum_both_axes",
        [
            0x7fefffffffffffff,
            0x7fefffffffffffff,
            0xffefffffffffffff,
            0xffefffffffffffff,
        ],
        [Expected {
            dx: ext(0x43ff, 0xfffffffffffff800),
            dx_squared: ext(0x4800, 0xfffffffffffff000),
            dy: ext(0x43ff, 0xfffffffffffff800),
            dy_squared: ext(0x4800, 0xfffffffffffff000),
            distance: ext(0x4801, 0xfffffffffffff000),
            stored: 0x7ff0000000000000,
            strict_below: false,
        }; 2],
    ),
    (
        "large_cancel_adjacent",
        [0x7fefffffffffffff, 0, 0x7feffffffffffffe, 0],
        [Expected {
            dx: ext(0x43ca, 0x8000000000000000),
            dx_squared: ext(0x4795, 0x8000000000000000),
            dy: ZERO,
            dy_squared: ZERO,
            distance: ext(0x4795, 0x8000000000000000),
            stored: 0x7ff0000000000000,
            strict_below: false,
        }; 2],
    ),
    (
        "two_to_53_and_one",
        [0x4340000000000000, 0x3ff0000000000000, 0, 0],
        [Expected {
            dx: ext(0x4034, 0x8000000000000000),
            dx_squared: ext(0x4069, 0x8000000000000000),
            dy: ONE,
            dy_squared: ONE,
            distance: ext(0x4069, 0x8000000000000000),
            stored: 0x4690000000000000,
            strict_below: false,
        }; 2],
    ),
];

#[test]
fn pc53_and_unchanged_pc64_match_independent_fraction_intermediate_vectors() {
    for &(name, [x, y, qx, qy], profiles) in VECTORS {
        for (admission, expected) in [cap(), admit_control_word(0x1332).unwrap()]
            .into_iter()
            .zip(profiles)
        {
            let profile = admission.profile_control_word();
            let dx = admission.sub(wide(x), wide(qx)).unwrap();
            let xx = admission.mul(dx, dx).unwrap();
            let dy = admission.sub(wide(y), wide(qy)).unwrap();
            let yy = admission.mul(dy, dy).unwrap();
            let distance = admission.add(yy, xx).unwrap();
            for (stage, actual, reference) in [
                ("dx", dx, expected.dx),
                ("dx squared", xx, expected.dx_squared),
                ("dy", dy, expected.dy),
                ("dy squared", yy, expected.dy_squared),
                ("distance", distance, expected.distance),
            ] {
                assert_eq!(
                    f::to_ext80_nearest(actual),
                    Ok(reference),
                    "{name} {profile:#06x} {stage}"
                );
            }
            let stored = if expected.stored == f64::INFINITY.to_bits() {
                Err(NumericError::Overflow)
            } else {
                Ok(expected.stored)
            };
            assert_eq!(
                f::to_f64_nearest(distance).map(f64::to_bits),
                stored,
                "{name} {profile:#06x} stored distance"
            );
            let out = evaluate(
                &admission,
                qx,
                qy,
                (-3f64).to_bits(),
                &mut Rows::at(&[(x, y)]),
            )
            .unwrap();
            assert_eq!(
                out.selected_native_id,
                expected.strict_below.then_some(100001),
                "{name} {profile:#06x} selected ID"
            );
            assert_eq!(
                out.final_best_qword,
                if expected.strict_below {
                    expected.stored
                } else {
                    INITIAL_BEST_QWORD
                },
                "{name} {profile:#06x} final distance"
            );
        }
    }
}
