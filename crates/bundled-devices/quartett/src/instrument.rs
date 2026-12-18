//! One player with its instrument: player → four strings (at 1× or 2×) → half-band decimator → bridge and body.

use crate::body::*;
use crate::dsp::*;
use crate::instruments::*;
use crate::player::*;
use crate::string::*;

pub struct Instrument {
    pub player: Player,
    strings: [BowString; 4],
    pub body: Body,
    radiation: Option<crate::arco::Radiation>,
    memory: bool,
    hb: Halfband,
    k: usize,
    pub n: u64,
}

impl Instrument {
    pub fn new(kind: Inst, art: Art, material: StringType, mute: bool) -> Self {
        let mut m = model(kind);
        let bowed_bass = kind == Inst::Bass && art == Art::Arco;
        if bowed_bass {
            m.vib_cents = 24.;
            m.dense_lp = 3800.;
            m.dense_tilt = -0.22;
            m.hill = (1320., 1.05, 10.);
        }
        let fs = FS * 2.;
        let seed = 1_u32;
        let p = Params {
            art,
            ..Params::default()
        };
        let strings = std::array::from_fn(|s| {
            let f_open = midi_hz(m.open[s] as f32, p.a4);
            let disp = m.disp[s];
            let mut st = BowString::new(
                fs,
                f_open,
                m.z[s],
                m.t60_open[s],
                disp,
                seed.wrapping_mul(31).wrapping_add(s as u32),
            );
            if bowed_bass {
                st.contact = Some(crate::arco::Contact::new(seed ^ (s as u32 + 11), fs));
            }
            st.friction = match kind {
                Inst::Violin | Inst::Viola => Friction::Thermal,
                _ => Friction::Curve,
            };
            st.tor_ratio = m.tors_ratio;
            st.noise_amp = 0.004;
            let (hi, fing) = m.t60_hi(material, s);
            st.t60_hi = hi;
            st.hi_fingered = fing;
            st
        });
        let body = Body::new(
            &m,
            &BodyCfg {
                wood: bowed_bass,
                fscale: 1.,
                wolf: if kind == Inst::Cello { 0.6 } else { 0.2 },
                resonance: 1.,
                mute,
                seed,
            },
        );
        Instrument {
            player: Player::new(m, p),
            strings,
            body,
            radiation: bowed_bass.then(crate::arco::Radiation::new),
            memory: bowed_bass,
            hb: Halfband::new(),
            k: 0,
            n: 0,
        }
    }

    pub fn reset(&mut self) {
        self.player = Player::new(self.player.m.clone(), self.player.p.clone());
        for (index, string) in self.strings.iter_mut().enumerate() {
            string.reset(index as u32);
        }
        self.body.reset();
        if let Some(rad) = &mut self.radiation {
            rad.reset();
        }
        self.hb.reset();
        self.n = 0;
        self.k = 0;
    }

    #[inline]
    fn oversample<const MEMORY: bool>(&mut self, bridge: f32) -> f32 {
        let (mut a, mut b) = (0., 0.);
        for s in &mut self.strings {
            // Both substeps see the same bridge velocity.
            a += s.advance::<MEMORY>(bridge);
            b += s.advance::<MEMORY>(bridge);
        }
        self.hb.tick(a, b)
    }

    /// One output sample at 48 kHz.
    #[inline]
    pub fn tick(&mut self) -> [f32; 2] {
        if self.k == 0 {
            let t = self.n as f64 / FS as f64;
            self.player.step(t);
            for s in 0..4 {
                self.strings[s].ctl = self.player.ctl[s];
                let c = &mut self.strings[s].ctl;
                if self.player.m.kind == Inst::Bass
                    && self.player.p.art == Art::Arco
                    && c.fingered
                    && c.b < 0.002
                {
                    c.damp = c.damp.max(0.98);
                }
                if let Some((amp, w)) = self.player.take_pluck(s, t) {
                    self.strings[s].pluck(amp, w, !self.player.p.art.bowed());
                }
            }
        }
        self.k = (self.k + 1) & 15;
        self.n += 1;
        let v_br = self.body.v_br;
        let f = if self.memory {
            self.oversample::<true>(v_br)
        } else {
            self.oversample::<false>(v_br)
        };
        let x = self.body.tick(f);
        match &mut self.radiation {
            Some(r) => r.tick(x),
            None => x,
        }
    }
}
