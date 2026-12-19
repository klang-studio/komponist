//! Pipe's live-values frame for the native Works canvas.

/// Signal-tap identifier.
pub const TAP: &str = "pipe-motion";

/// Canvas channels in wire order.
pub const CHANNELS: [&str; 14] = [
    "wind-travel",
    "tremulant",
    "horn",
    "drum",
    "wheel",
    "scanner",
    "bellows-travel",
    "reed-high",
    "reed-upper",
    "reed-middle",
    "reed-lower",
    "reed-low",
    "bellows-direction",
    "energy",
];

/// Active treble ranks, from the low bank to the high bank, shared with the DSP registration.
pub fn treble_banks(index: usize, harmonium: bool) -> [bool; 5] {
    use crate::reeds::{Build, Register};
    let build = if harmonium {
        Build::Harmonium
    } else {
        Build::Accordion
    };
    let mask = Register::ALL
        .get(index)
        .map_or(0, |register| register.banks(build, false));
    std::array::from_fn(|bank| mask & (1 << bank) != 0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tap_reports_the_active_model_without_allocating() {
        let mut pipe = crate::dsp();
        let tap = pipe.tap().expect("Pipe publishes native canvas activity");
        let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
        let mut frame = [0.0; 16];
        let model = crate::SPEC
            .wire(&komponist_model::params::ParamId::new("model"))
            .unwrap() as usize;
        assert!(tap.read_latest(&mut frame).is_none());
        for selection in [2.0, 3.0, 0.0, 1.0] {
            tap.want_frames(4096);
            assert_no_alloc::assert_no_alloc(|| {
                pipe.set_param(model, selection);
                pipe.note_on(69, 100);
                for _ in 0..16 {
                    pipe.process([&[], &[]], [&mut left, &mut right]);
                }
            });
            tap.read_latest(&mut frame).unwrap();
            assert!(frame.iter().all(|sample| sample.is_finite()));
            assert!(frame[13] > 0.0);
            match selection as u8 {
                2 => assert!(frame[0] < 0.0),
                3 => assert!(frame[6] > 0.0 && frame[7..12].iter().any(|&value| value > 0.0)),
                _ => assert!(frame[2] != 0.0 && frame[3] != 0.0),
            }
        }
    }
}
