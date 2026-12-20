//! One player with its instrument: player → four strings (at 1× or 2×) → half-band decimator → bridge and body.

use crate::body::*;
use crate::dsp::*;
use crate::instruments::*;
use crate::player::*;
use crate::string::*;

pub struct Instrument {
    pub player: Player,
    pub(crate) strings: [BowString; 4],
    pub body: Body,
    radiation: Option<crate::arco::Radiation>,
    memory: bool,
    hb: Halfband,
    k: usize,
    pub n: u64,
}

impl Instrument {
    pub fn new(kind: Inst, art: Art, material: StringType, mute: bool) -> Self {
        Self::prepared(kind, art, material, mute, 1, 1.)
    }
    pub fn prepared(
        kind: Inst,
        art: Art,
        material: StringType,
        mute: bool,
        seed: u32,
        fscale: f32,
    ) -> Self {
        let mut m = model(kind);
        let bowed_bass = kind == Inst::Bass && art.uses_arco_bass();
        if bowed_bass {
            m.vib_cents = 24.;
            m.dense_lp = 3800.;
            m.dense_tilt = -0.22;
            m.hill = (1320., 1.05, 10.);
        }
        let fs = FS * 2.;
        let p = Params {
            art,
            seed,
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
                fscale,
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

    pub fn configure(
        &mut self,
        material: StringType,
        noise: f32,
        mute: bool,
        resonance: f32,
        wolf: f32,
    ) {
        let m = &self.player.m;
        for (i, s) in self.strings.iter_mut().enumerate() {
            (s.t60_hi, s.hi_fingered) = m.t60_hi(material, i);
            s.noise_amp = 0.004 * noise;
            s.snap = if self.player.p.art == Art::Pizz {
                self.player.p.snap
            } else {
                0.
            };
            s.tune(midi_hz(m.open[i] as f32, self.player.p.a4), self.n == 0);
        }
        self.body.configure(m, self.memory, mute, resonance, wolf);
    }
    pub fn reset(&mut self) {
        self.player = Player::new(self.player.m.clone(), self.player.p.clone());
        for (index, string) in self.strings.iter_mut().enumerate() {
            string.reset(self.player.p.seed, index as u32);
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
                    && self.player.p.art.uses_arco_bass()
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

#[cfg(test)]
mod physics {
    use super::*;
    fn violin(art: Art, mute: bool) -> Instrument {
        let mut v = Instrument::new(Inst::Violin, art, StringType::Synthetic, mute);
        v.player.p.vibrato = 0.;
        v
    }

    fn spectrum(mut v: Instrument, key: u8) -> Vec<f64> {
        const N: usize = 65536;
        v.player.chord(0., &[(key, 92)]);
        for _ in 0..12000 {
            v.tick();
        }
        let mut real = Vec::with_capacity(N);
        for i in 0..24000 {
            let phase = std::f64::consts::TAU * i as f64 / 24000.;
            real.push(f64::from(v.tick()[0]) * (1. - phase.cos()));
        }
        real.resize(N, 0.);
        let mut imag = vec![0.; N];
        fft(&mut real, &mut imag);
        real.into_iter()
            .zip(imag)
            .map(|(r, i)| r * r + i * i)
            .collect()
    }
    #[test]
    fn bowed_a_is_in_tune_and_the_mute_attenuates_the_bridge_hill() {
        let dry = spectrum(violin(Art::Arco, false), 69);
        let muted = spectrum(violin(Art::Arco, true), 69);
        let bin = |hz: f64| (hz * dry.len() as f64 / f64::from(FS)).round() as usize;
        let peak = (bin(420.)..bin(460.))
            .max_by(|&a, &b| dry[a].total_cmp(&dry[b]))
            .unwrap();
        let [a, b, c] = [peak - 1, peak, peak + 1].map(|i| dry[i].ln());
        let hz =
            (peak as f64 + 0.5 * (a - c) / (a - 2. * b + c)) * f64::from(FS) / dry.len() as f64;
        assert!((1200. * (hz / 440.).log2()).abs() < 3., "{hz} Hz");
        let band = bin(2000.)..bin(3000.);
        assert!(muted[band.clone()].iter().sum::<f64>() < dry[band].iter().sum());
    }

    #[test]
    fn open_pizzicato_decays_more_slowly_than_a_stopped_unison() {
        let decay = |s| {
            let mut v = violin(Art::Pizz, false);
            v.configure(StringType::Synthetic, 1., false, 0., 0.2);
            v.player.p.forced = Some(s);
            v.player.chord(0., &[(69, 98)]);
            let mut energy = || (0..12000).map(|_| v.tick()[0].powi(2)).sum::<f32>();
            let start = energy();
            energy();
            energy() / start
        };
        let open = decay(2);
        let stopped = decay(1);
        assert!(open < 0.1 && open > stopped, "{open} vs {stopped}");
    }

    #[test]
    fn slip_intervals_follow_the_played_period() {
        let mut v = violin(Art::Arco, false);
        v.player.chord(0., &[(69, 90)]);
        for _ in 0..24000 {
            v.tick();
        }
        let mut force = Vec::new();
        for _ in 0..24000 {
            v.tick();
            force.push(v.body.force());
        }
        let diff: Vec<_> = force.windows(2).map(|p| p[1] - p[0]).collect();
        let max = diff.iter().copied().map(f32::abs).fold(0., f32::max);
        // A major slip creates a steep corner in bridge force. Count only
        // peaks above half height to reject the much smaller reflected edge.
        let peaks: Vec<_> = diff
            .windows(3)
            .enumerate()
            .filter(|(_, w)| {
                w[1].abs() > 0.5 * max && w[1].abs() > w[0].abs() && w[1].abs() > w[2].abs()
            })
            .map(|(i, _)| i)
            .collect();
        assert!((219..=221).contains(&peaks.len()));
        assert!(
            peaks
                .windows(2)
                .all(|p| (106..=112).contains(&(p[1] - p[0])))
        );
    }
    #[test]
    fn g_on_the_d_string_drives_the_unbowed_g() {
        let energy = |coupling| {
            let mut v = violin(Art::Arco, false);
            v.configure(StringType::Synthetic, 1., false, coupling, 0.2);
            v.player.p.forced = Some(1);
            v.player.chord(0., &[(67, 90)]);
            let mut energy = 0.;
            for _ in 0..24000 {
                v.tick();
                assert_eq!(v.player.ctl[0].b, 0.);
                energy += v.strings[0].bridge_wave().powi(2);
            }
            energy
        };
        assert_eq!(energy(0.), 0.);
        assert!(energy(1.) > 1e-8);
    }

    #[test]
    fn harmonic_touch_suppresses_the_open_fundamental() {
        let mut v = violin(Art::Harmonics, false);
        v.player.p.forced = Some(0);
        let bins = spectrum(v, 67);
        let energy = |hz: f64| {
            let centre = (hz * bins.len() as f64 / f64::from(FS)).round() as usize;
            bins[centre - 4..=centre + 4].iter().sum::<f64>()
        };
        assert!(energy(392.) > 100. * energy(196.));
    }

    #[test]
    fn minimum_pressure_surface_sound() {
        let mut v = violin(Art::Arco, false);
        v.player.p.pressure = -1.;
        let bins = spectrum(v, 69);
        let energy = |hz: f64| {
            let centre = (hz * bins.len() as f64 / f64::from(FS)).round() as usize;
            bins[centre - 4..=centre + 4].iter().sum::<f64>()
        };
        assert!(
            energy(880.) > energy(440.),
            "{} vs {}",
            energy(880.),
            energy(440.)
        );
    }
}
