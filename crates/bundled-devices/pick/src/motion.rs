//! Live frame: one-based fret and stroke positions (zero at rest), six course levels, last stroke
//! position and its age in seconds. Slots 14 and 15 are six-bit activity masks for primary and
//! partner strings. Bit zero denotes the lowest course. Exclude sympathetic vibration.
use crate::string::StringVoice;
pub struct Motion {
    pub frets: [f32; 6],
    pub stroke: Option<(usize, u64)>,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            frets: [-1.; 6],
            stroke: None,
        }
    }
}
impl Motion {
    pub fn frame(&self, strings: &[StringVoice], now: u64) -> [f32; 16] {
        let mut frame = [0.; 16];
        frame[..6].copy_from_slice(&self.frets.map(|f| f + 1.));
        for (i, s) in strings.iter().enumerate() {
            let level = s.level();
            frame[6 + i % 6] += level;
            if s.played && level > 1e-7 {
                frame[14 + i / 6] += (1u8 << (i % 6)) as f32;
            }
        }

        if let Some((c, t)) = self.stroke {
            frame[12] = c as f32 + 1.;
            frame[13] = (now - t) as f32 * 1e-6;
        }
        frame
    }
}
