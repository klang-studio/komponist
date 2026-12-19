//! The device-canvas frame carried by the generic live-values signal tap.

/// Signal-tap identifier.
pub const TAP: &str = "drum-activity";
/// Channels in wire order. The per-object values contain the smoothed close-signal peak.
pub const CHANNELS: [&str; 14] = [
    "strike", "object", "key", "velocity", "opening", "kick", "snare", "clap", "tom1", "tom2",
    "tom3", "hats", "ride", "crash",
];

#[derive(Default)]
pub(crate) struct Activity {
    pub(crate) observed: bool,
    serial: u16,
    object: usize,
    key: u8,
    velocity: u8,
    hat_open: bool,
    energy: [f32; 9],
}

impl Activity {
    pub(crate) fn strike(&mut self, object: usize, key: u8, velocity: u8) {
        self.serial = self.serial.wrapping_add(1);
        self.object = object;
        self.key = key;
        self.velocity = velocity;
        match key {
            46 => self.hat_open = true,
            42 | 44 => self.hat_open = false,
            _ => {}
        }
    }

    pub(crate) fn advance(&mut self, seconds: f32, observed: bool) {
        self.observed = observed;
        // Hold fast transients long enough to reach the next display frame.
        let release = (-seconds * 22.0).exp();
        for peak in &mut self.energy {
            *peak *= release;
            if *peak < 0.001 {
                *peak = 0.0;
            }
        }
    }

    pub(crate) fn peak(&mut self, object: usize, peak: f32) {
        self.energy[object] = self.energy[object].max(peak.min(1.0));
    }

    pub(crate) fn frame(&self, opening: f32) -> [f32; 16] {
        let mut frame = [0.0; 16];
        frame[0] = f32::from(self.serial);
        frame[1] = self.object as f32;
        frame[2] = f32::from(self.key);
        frame[3] = f32::from(self.velocity) / 127.0;
        frame[4] = if self.hat_open && self.energy.iter().any(|&value| value != 0.0) {
            opening.clamp(0.0, 1.0)
        } else {
            0.0
        };
        frame[5..14].copy_from_slice(&self.energy);
        frame
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn strike_metadata_survives_silence_and_decay() {
        let mut activity = super::Activity::default();
        activity.strike(0, 36, 127);
        assert_eq!(&activity.frame(0.0)[..4], &[1.0, 0.0, 36.0, 1.0]);
        activity.peak(0, 0.75);
        activity.advance(1.0, true);
        let frame = activity.frame(0.0);
        assert_eq!(&frame[..4], &[1.0, 0.0, 36.0, 1.0]);
        assert_eq!(&frame[5..14], &[0.0; 9]);
    }

    #[test]
    fn drum_activity_tracks_hits_and_returns_to_rest_without_allocating() {
        let mut dsp = crate::dsp();
        let tap = dsp.tap().expect("drum activity tap");
        let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
        let mut frame = [0.0; 16];
        tap.want_frames(2048);
        assert_no_alloc::assert_no_alloc(|| {
            dsp.note_on(46, 100);
            dsp.process([&[], &[]], [&mut left, &mut right]);
        });
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(&frame[..3], &[1.0, 6.0, 46.0]);
        assert!((frame[3] - 100.0 / 127.0).abs() < 1e-6);
        assert!(frame[4] > 0.0 && frame[11] > 0.0);
        dsp.note_on(42, 110);
        dsp.process([&[], &[]], [&mut left, &mut right]);
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(frame[0], 2.0);
        assert_eq!(frame[4], 0.0);
        dsp.reset();
        dsp.process([&[], &[]], [&mut left, &mut right]);
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(frame, [0.0; 16]);
    }
}
