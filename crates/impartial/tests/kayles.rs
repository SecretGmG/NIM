use impartial::{Evaluator, kayles::Kayles};

/// OEIS A002186.
const KAYLES: [usize; 36] = [
    0, 1, 2, 3, 1, 4, 3, 2, 1, 4, 2, 6, 4, 1, 2, 7, 1, 4, 3, 2, 1, 4, 6, 7, 4, 1, 2, 8, 5, 4, 7, 2,
    1, 8, 6, 7,
];

#[test]
fn kayles_sequence() {
    for threads in [1, 4] {
        let evaluator = Evaluator::with_threads(threads);
        for (pins, &expected) in KAYLES.iter().enumerate() {
            assert_eq!(evaluator.nimber(&[Kayles(pins)]), expected, "kayles {pins}");
        }
    }
}

#[test]
fn sums_xor() {
    let evaluator = Evaluator::with_threads(2);
    assert_eq!(evaluator.nimber(&[Kayles(5), Kayles(11)]), 4 ^ 6);
    assert_eq!(evaluator.nimber(&[]), 0);
    assert_eq!(
        evaluator.cached_nimber(&[Kayles(5), Kayles(11)]),
        Some(4 ^ 6)
    );
}

#[test]
fn large_kayles_is_periodic() {
    // Kayles is periodic with period 12 from 71 on.
    let evaluator = Evaluator::new();
    assert_eq!(
        evaluator.nimber(&[Kayles(1000)]),
        evaluator.nimber(&[Kayles(1000 - 12 * 70)])
    );
}

#[test]
fn cancellation_releases_claims() {
    use std::sync::atomic::AtomicBool;
    let evaluator = Evaluator::with_threads(2);
    assert!(
        evaluator
            .try_nimber(&[Kayles(50)], &AtomicBool::new(true))
            .is_err()
    );
    assert_eq!(evaluator.stats().cached, 0);
    assert_eq!(evaluator.nimber(&[Kayles(50)]), 2);
}
