//! Contact pulses (concept §4.2). A stick or beater hitting a head is a Hertz contact
//! `F = K δ^p`; its force pulse is close to a half sine whose length shrinks with the velocity as
//! `τ ∝ v^−(p−1)/(p+1)`. Kessel writes that half sine directly (the spike integrated the contact
//! per strike, which allocates): the area is the strike velocity, so the momentum is right, and the
//! length gives the brightness. Overlapping strikes (flams, rolls) add in a [`PulseBuf`].

/// The longest contact a strike asks for (s): the felt beater at velocity 0.01 (2.8 ms ×
/// 0.01^−3/7, 20.2 ms), with a margin.
const MAX_CONTACT: f32 = 0.025;

/// A contact: Hertz exponent and contact time at full velocity.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Hertz exponent `p` (1.5 for a stick on a head, 2.5 for a felt beater).
    pub p: f32,
    /// Contact time (s) at velocity 1.
    pub tau: f32,
}

impl Contact {
    pub const fn new(p: f32, tau: f32) -> Self {
        Contact { p, tau }
    }

    /// Contact time (s) at velocity `v`.
    pub fn time(&self, v: f32) -> f32 {
        let e = (self.p - 1.0) / (self.p + 1.0);
        self.tau * v.clamp(0.01, 1.0).powf(-e)
    }
}

/// Pending force samples; strikes add, `read` consumes.
pub struct PulseBuf {
    /// A ring of at least twice the longest contact at the rate it was made for.
    buf: Vec<f32>,
    pos: usize,
    pending: usize,
}

impl PulseBuf {
    /// Non-RT: allocates the ring for rate `fs` (at least 4096 frames).
    pub fn new(fs: f32) -> Self {
        let len = (2 * (MAX_CONTACT * fs).ceil() as usize)
            .next_power_of_two()
            .max(4096);
        PulseBuf {
            buf: vec![0.0; len],
            pos: 0,
            pending: 0,
        }
    }

    /// Adds the half-sine pulse of `contact` at velocity `v` (area `v × gain`) at rate `fs`,
    /// starting `delay` frames from now.
    pub fn strike(&mut self, contact: Contact, v: f32, gain: f32, fs: f32, delay: usize) {
        let ring = self.buf.len();
        let n = ((contact.time(v) * fs).round() as usize).clamp(1, ring / 2);
        let delay = delay.min(ring / 2 - 1);
        // The sampled half sine sums to 1 / sin(π / 2n): scaled to the requested area at every
        // length (π / 2n, the continuous half sine's, overshoots short pulses: π / 2 for one
        // frame).
        let a = v * gain * (std::f32::consts::PI / (2.0 * n as f32)).sin();
        let step = std::f32::consts::PI / n as f32;
        for i in 0..n {
            let j = (self.pos + delay + i) % ring;
            self.buf[j] += a * ((i as f32 + 0.5) * step).sin();
        }
        self.pending = self.pending.max(delay + n);
    }

    /// Moves the next `out.len()` force samples into `out` (overwriting).
    pub fn read(&mut self, out: &mut [f32]) {
        if self.pending == 0 {
            out.fill(0.0);
            return;
        }
        for o in out.iter_mut() {
            *o = self.buf[self.pos];
            self.buf[self.pos] = 0.0;
            self.pos = (self.pos + 1) % self.buf.len();
        }
        self.pending = self.pending.saturating_sub(out.len());
    }

    pub fn busy(&self) -> bool {
        self.pending > 0
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.pending = 0;
    }
}
