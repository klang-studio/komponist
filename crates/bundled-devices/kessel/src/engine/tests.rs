//! Tests of the engine's internals: the model switch's fade (F03), the kit tuning's reach (F02),
//! the sympathetic resonance's receivers (F04, F05).

use super::*;

/// The fade of `ModelSwitch` over the block partition `blocks` (frames per block, each ≤ `MAX_BLOCK`)
/// of an old model that plays 1.0 until it is released (the engine resets it then): the faded
/// samples and how often the old model was released.
fn fade_over(blocks: impl Iterator<Item = usize>, total: usize) -> (Vec<f32>, usize) {
    let mut sw = ModelSwitch::new(48_000.0);
    sw.latch(ANALOG);
    let mut out = Vec::new();
    let mut released = 0;
    let mut bufs = [[0.0; MAX_BLOCK]; 2];
    for n in blocks {
        if out.len() >= total {
            break;
        }
        bufs[ACOUSTIC][..n].fill(if released == 0 { 1.0 } else { 0.0 });
        if let Some(old) = sw.fade(&mut bufs, n) {
            assert_eq!(old, ACOUSTIC);
            released += 1;
        }
        out.extend_from_slice(&bufs[ACOUSTIC][..n]);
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
