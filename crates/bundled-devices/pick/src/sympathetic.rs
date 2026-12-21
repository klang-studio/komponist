//! One-way coupling. The receiving strings never contribute to the drive.
use crate::dsp::DcBlock;
pub struct Bridge {
    dc: DcBlock,
    pub drive: f32,
}
impl Default for Bridge {
    fn default() -> Self {
        Self {
            dc: DcBlock::new(5.),
            drive: 0.,
        }
    }
}
impl Bridge {
    pub fn update(&mut self, played: f32, amount: f32) {
        self.drive = self.dc.tick(played) * 0.0025 * amount;
    }
}
