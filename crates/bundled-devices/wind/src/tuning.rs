pub fn hz(midi: f32) -> f32 {
    440. * ((midi - 69.) / 12.).exp2()
}
#[derive(Default, Clone, Copy)]
pub struct Glide {
    pub current: f32,
    target: f32,
    left: usize,
}
impl Glide {
    pub fn start(&mut self, from: f32, to: f32, ms: f32, sr: f32) {
        self.left = (ms * 0.001 * sr) as usize;
        self.current = if self.left == 0 { to } else { from };
        self.target = to;
    }
    pub fn advance(&mut self, count: usize) {
        if self.left > 0 {
            let step = count.min(self.left);
            self.current += (self.target - self.current) * (step as f32 / self.left as f32);
            self.left -= step;
        }
    }
}
