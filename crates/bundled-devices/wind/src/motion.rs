//! Read-only performance values for the future instrument panel.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    pub key: u8,
    pub note: u8,
    pub register: u8,
    pub breath: f32,
    pub voices: u8,
}
