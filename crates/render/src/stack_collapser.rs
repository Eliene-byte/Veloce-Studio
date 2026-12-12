//! Algebraic collapse of stacked geometric effects into one affine matrix.
//!
//! Scale, position, rotation, zoom, shake, wiggle and skew are all affine maps, so a stack of them
//! composes into a single transform. Evaluating that transform costs one matrix application per
//! point, no matter how many effects were stacked. Non-finite inputs never reach the result: they
//! are replaced by identity and counted, so a damaged effect degrades to "no effect" instead of
//! poisoning the frame with NaN or infinity.

use veloce_geom::Affine;

/// The composed transform of a stack and how many inputs were rejected while composing it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collapsed {
    pub transform: Affine,
    pub rejected: usize,
}

fn is_finite_affine(t: &Affine) -> bool {
    [t.a, t.b, t.c, t.d, t.e, t.f].iter().all(|v| v.is_finite())
}

/// Composes `stack` into one transform. Element 0 runs first, the last element runs last.
///
/// Time is O(n) and memory is O(1). A non-finite input is skipped (identity) and counted. If the
/// composed result overflows to a non-finite value, the result is identity and counted as one
/// more rejection.
pub fn collapse(stack: &[Affine]) -> Collapsed {
    let mut acc = Affine::IDENTITY;
    let mut rejected = 0usize;
    for t in stack {
        if !is_finite_affine(t) {
            rejected += 1;
            continue;
        }
        acc = t.then_apply(&acc);
    }
    if !is_finite_affine(&acc) {
        return Collapsed { transform: Affine::IDENTITY, rejected: rejected + 1 };
    }
    Collapsed { transform: acc, rejected }
}

#[cfg(test)]
mod tests {
    use super::*;
    use veloce_geom::Vec2;

    fn close(a: Vec2, b: Vec2, tol: f64) -> bool {
        (a.x - b.x).abs() <= tol && (a.y - b.y).abs() <= tol
    }

    #[test]
    fn empty_stack_is_identity() {
        let c = collapse(&[]);
        assert_eq!(c.transform, Affine::IDENTITY);
        assert_eq!(c.rejected, 0);
    }

    #[test]
    fn order_is_first_to_last() {
        // Scale ×2 first, then move +10 on x: (1,0) → (2,0) → (12,0).
        let stack = [Affine::scale(2.0, 2.0), Affine::translate(10.0, 0.0)];
        let p = collapse(&stack).transform.apply(Vec2::new(1.0, 0.0));
        assert!(close(p, Vec2::new(12.0, 0.0), 1e-12));
    }

    #[test]
    fn non_finite_input_is_skipped_and_counted() {
        let bad = Affine { a: f64::NAN, ..Affine::IDENTITY };
        let stack = [Affine::translate(3.0, 0.0), bad];
        let c = collapse(&stack);
        assert_eq!(c.rejected, 1);
        assert!(close(c.transform.apply(Vec2::new(0.0, 0.0)), Vec2::new(3.0, 0.0), 1e-12));
    }

    #[test]
    fn layer_to_output_matches_the_original_chain() {
        let motion = Affine::motion(Vec2::new(30.0, -12.0), Vec2::new(0.8, 1.2), 17.0, Vec2::new(5.0, 9.0));
        for (out, px) in [(1.0f32, 1.0f32), (0.5, 2.0), (0.25, 0.125)] {
            let original = Affine::scale(out as f64, out as f64)
                .then_apply(&motion)
                .then_apply(&Affine::scale(1.0 / px as f64, 1.0 / px as f64));
            let fused = crate::layer_to_output(out, &motion, px);
            for p in [Vec2::new(3.0, 4.0), Vec2::new(100.0, -50.0)] {
                let (a, b) = (fused.apply(p), original.apply(p));
                let tol = 1e-9 * (1.0 + a.x.abs().max(a.y.abs()));
                assert!(close(a, b, tol), "out={out} px={px}: {a:?} != {b:?}");
            }
        }
    }

    #[test]
    fn overflowing_result_falls_back_to_identity() {
        let stack = vec![Affine::scale(1e10, 1e10); 40];
        let c = collapse(&stack);
        assert_eq!(c.transform, Affine::IDENTITY);
        assert_eq!(c.rejected, 1);
    }

    /// 7,000 stacked geometric effects: the collapsed matrix must match sequential application at
    /// every sample point and stay finite. The check is numerical; this test does not measure
    /// memory.
    #[test]
    fn stress_test_7000_stacked_effects() {
        let mut stack = Vec::with_capacity(7000);
        for i in 0..7000u32 {
            let t = match i % 4 {
                0 => Affine::scale(1.0001, 1.0001),
                1 => Affine::rotate_deg(0.01),
                2 => Affine::translate(0.05, -0.03),
                _ => Affine::scale(0.9999, 1.0002),
            };
            stack.push(t);
        }
        let c = collapse(&stack);
        assert_eq!(c.rejected, 0);
        assert!(is_finite_affine(&c.transform));

        for p in [Vec2::new(0.0, 0.0), Vec2::new(640.0, 360.0), Vec2::new(-1920.0, 1080.0)] {
            let mut seq = p;
            for t in &stack {
                seq = t.apply(seq);
            }
            let fused = c.transform.apply(p);
            let tol = 1e-9 * (1.0 + seq.x.abs().max(seq.y.abs()));
            assert!(close(fused, seq, tol), "fused {fused:?} != sequential {seq:?}");
        }
    }
}
