//! Tests of the engine's internals: the model switch's fade (F03, F23), the kit tuning's reach (F02),
//! the sympathetic resonance's receivers (F04, F05).

use super::*;

/// The fade of `ModelTransition` over the block partition `blocks` (frames per block, each ≤ `MAX_BLOCK`)
/// of an old model that plays 1.0 until it is released (the engine resets it then): the faded
/// samples and how often the old model was released.
fn fade_over(blocks: impl Iterator<Item = usize>, total: usize) -> (Vec<f32>, usize) {
    let mut sw = ModelTransition::new(48_000.0);
    sw.latch(ModelKind::Analog, true);
    let mut out = Vec::new();
    let mut released = 0;
    let mut bufs = [[0.0; MAX_BLOCK]; ModelKind::COUNT];
    for n in blocks {
        if out.len() >= total {
            break;
        }
        bufs[ModelKind::Acoustic.index()][..n].fill(if released == 0 { 1.0 } else { 0.0 });
        bufs[ModelKind::Analog.index()][..n].fill(0.0);
        let ended = sw.apply(&mut bufs, n);
        assert!(
            !ended[ModelKind::Analog.index()],
            "the new model was released"
        );
        if ended[ModelKind::Acoustic.index()] {
            released += 1;
        }
        out.extend_from_slice(&bufs[ModelKind::Acoustic.index()][..n]);
    }
    (out, released)
}

#[test]
fn the_model_fade_is_one_linear_ramp_whatever_the_blocks() {
    let len = (MODEL_FADE * 48_000.0) as usize;
    let total = len + 3 * MAX_BLOCK;
    let expected: Vec<f32> = (0..total)
        .map(|k| (len.saturating_sub(k)) as f32 / len as f32)
        .collect();
    let irregular = [
        7, 64, 3, 50, 1, 64, 33, 64, 2, 64, 64, 17, 64, 64, 64, 64, 64, 64,
    ];
    let partitions: Vec<(String, Vec<usize>)> = [1, 32, 48, 64]
        .into_iter()
        .map(|n| (format!("{n}"), vec![n; total.div_ceil(n) + 1]))
        .chain(std::iter::once((
            "irregular".to_owned(),
            irregular.to_vec(),
        )))
        .collect();
    for (name, blocks) in partitions {
        assert!(
            blocks.iter().sum::<usize>() >= total,
            "{name}: too few blocks"
        );
        let (out, released) = fade_over(blocks.into_iter(), total);
        for (k, (got, want)) in out.iter().zip(&expected).enumerate() {
            assert_eq!(got, want, "blocks of {name}: sample {k}");
        }
        assert_eq!(
            out.iter().filter(|v| **v != 0.0).count(),
            len,
            "blocks of {name}"
        );
        assert_eq!(released, 1, "blocks of {name}: the old model's release");
    }
}

/// The fade law holds through any sequence of switches (F23): switches back and forth at
/// random frames, in random blocks. Per frame, the selected model's gain only rises and every
/// other model's only falls, by at most one step of the fade, except that a released (silent)
/// model starts at 1 when it is selected; every gain stays in 0 … 1; a model is released
/// exactly when its gain reaches 0, once each time; the gains the buffers get are the ones the
/// transition reports.
#[test]
fn model_gains_follow_the_fade_law_and_release_once() {
    let mut rng = crate::filter::Rng::new(580);
    let fs = 48_000.0;
    for _ in 0..200 {
        let mut sw = ModelTransition::new(fs);
        let len = sw.len as f32;
        let step = 1.0 / len + 1e-6;
        let mut gains = sw.gains();
        let mut released = [false; ModelKind::COUNT];
        released.fill(true);
        released[ModelKind::Acoustic.index()] = false;
        for _ in 0..60 {
            if rng.uni() < 0.5 {
                let wanted = ModelKind::ALL[(rng.uni() * ModelKind::COUNT as f32) as usize];
                sw.latch(wanted, released[wanted.index()]);
                for m in 0..ModelKind::COUNT {
                    if sw.gains()[m] != gains[m] {
                        assert!(m == sw.model.index() && released[m] && sw.gains()[m] == 1.0);
                        released[m] = false;
                    }
                }
                gains = sw.gains();
            }
            let n = 1 + (rng.uni() * 63.0) as usize;
            // A released model is silent.
            let mut bufs = [[1.0; MAX_BLOCK]; ModelKind::COUNT];
            for m in 0..ModelKind::COUNT {
                if released[m] {
                    bufs[m] = [0.0; MAX_BLOCK];
                }
            }
            let ended = sw.apply(&mut bufs, n);
            for m in 0..ModelKind::COUNT {
                let mut g = gains[m];
                for &v in &bufs[m][..n] {
                    assert!((0.0..=1.0).contains(&v));
                    if m == sw.model.index() {
                        assert!(v >= g - 1e-6 && v <= g + step, "{v} after {g}");
                    } else {
                        assert!(v <= g + 1e-6 && v >= g - step, "{v} after {g}");
                    }
                    g = v;
                }
                assert_eq!(ended[m], gains[m] > 0.0 && sw.gains()[m] == 0.0);
                if ended[m] {
                    assert!(!released[m], "released twice");
                    released[m] = true;
                }
            }
            gains = sw.gains();
        }
    }
}
