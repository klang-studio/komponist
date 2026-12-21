//! Live frame: one-based fret and stroke positions (zero at rest), six course levels, last stroke
//! position and its age in seconds. The host requires a full 16-value frame.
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
            frame[6 + i % 6] += s.level();
        }

        if let Some((c, t)) = self.stroke {
            frame[12] = c as f32 + 1.;
            frame[13] = (now - t) as f32 * 1e-6;
        }
        frame
    }
}
