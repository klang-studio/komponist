//! String and body parameters for the four members of the violin family.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Inst {
    Violin,
    Viola,
    Cello,
    Bass,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StringType {
    Gut,
    Synthetic,
    Steel,
}

/// One body mode: frequency, quality factor, driving-point mobility at the bridge (m/(N·s)), radiation weight.
#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub f: f32,
    pub q: f32,
    pub mob: f32,
    pub rad: f32,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub kind: Inst,
    pub open: [u8; 4],
    pub lo: u8,
    pub hi: u8,
    /// Playing length of the bow hair, m.
    pub hair_m: f32,
    /// Characteristic impedance per string, kg/s (string I is the highest, index 3).
    pub z: [f32; 4],
    /// Open-string T60 at low frequencies (pizzicato, s), per string.
    pub t60_open: [f32; 4],
    /// Stiffness: first-order allpass coefficient (two stages) per string, at 96 kHz.
    pub disp: [f32; 4],
    /// Torsional/transverse fundamental ratio.
    pub tors_ratio: f32,
    /// Signature low modes (A0, CBR, B1−, B1+ …); filler modes are added up to `modal_top`.
    pub sig_modes: &'static [Mode],
    pub modal_top: f32,
    /// Index into `sig_modes` of the mode that makes the wolf.
    pub wolf_mode: usize,
    /// Bridge hill: centre, Q, gain dB.
    pub hill: (f32, f32, f32),
    /// Dense part of the body response: start frequency, decay time at that frequency (s).
    pub dense: (f32, f32),
    /// Spectral envelope of the dense part: tilt exponent above its start, roll-off corner (Hz).
    pub dense_tilt: f32,
    pub dense_lp: f32,
    /// Vibrato depth at 1, cents.
    pub vib_cents: f32,
    /// Bow mobility scaling of the body (heavier instruments have lower mobility).
    pub mob_scale: f32,
    /// Highest finger position (semitones above the open string) per string.
    pub max_pos: [i32; 4],
}

// Mode tables: frequencies from the literature (see research-sources.md), Q and mobility estimated; filler modes
// above are generated deterministically.
static VIOLIN_MODES: [Mode; 6] = [
    Mode {
        f: 275.0,
        q: 18.0,
        mob: 0.010,
        rad: 1.0,
    }, // A0 Helmholtz air mode
    Mode {
        f: 407.0,
        q: 40.0,
        mob: 0.020,
        rad: 0.15,
    }, // CBR (centre bout rotation), weak radiator
    Mode {
        f: 469.0,
        q: 30.0,
        mob: 0.012,
        rad: 0.25,
    }, // A1 cavity
    Mode {
        f: 475.0,
        q: 35.0,
        mob: 0.060,
        rad: 0.85,
    }, // B1− (Bissinger 2008 means)
    Mode {
        f: 541.0,
        q: 32.0,
        mob: 0.080,
        rad: 1.0,
    }, // B1+
    Mode {
        f: 700.0,
        q: 35.0,
        mob: 0.030,
        rad: 0.45,
    },
];
static VIOLA_MODES: [Mode; 6] = [
    Mode {
        f: 230.0,
        q: 18.0,
        mob: 0.008,
        rad: 1.0,
    },
    Mode {
        f: 345.0,
        q: 40.0,
        mob: 0.016,
        rad: 0.15,
    },
    Mode {
        f: 405.0,
        q: 30.0,
        mob: 0.010,
        rad: 0.25,
    },
    Mode {
        f: 390.0,
        q: 35.0,
        mob: 0.050,
        rad: 0.85,
    },
    Mode {
        f: 470.0,
        q: 32.0,
        mob: 0.065,
        rad: 1.0,
    },
    Mode {
        f: 610.0,
        q: 35.0,
        mob: 0.025,
        rad: 0.45,
    },
];
static CELLO_MODES: [Mode; 6] = [
    Mode {
        f: 100.0,
        q: 15.0,
        mob: 0.006,
        rad: 1.0,
    },
    Mode {
        f: 140.0,
        q: 40.0,
        mob: 0.010,
        rad: 0.15,
    },
    Mode {
        f: 160.0,
        q: 30.0,
        mob: 0.004,
        rad: 0.25,
    },
    Mode {
        f: 145.0,
        q: 35.0,
        mob: 0.020,
        rad: 0.8,
    },
    Mode {
        f: 178.0,
        q: 45.0,
        mob: 0.030,
        rad: 1.0,
    }, // the wolf mode (F3 ~ 175 Hz)
    Mode {
        f: 250.0,
        q: 35.0,
        mob: 0.012,
        rad: 0.5,
    },
];
static BASS_MODES: [Mode; 6] = [
    Mode {
        f: 60.0,
        q: 15.0,
        mob: 0.003,
        rad: 1.0,
    },
    Mode {
        f: 85.0,
        q: 40.0,
        mob: 0.004,
        rad: 0.15,
    },
    Mode {
        f: 95.0,
        q: 30.0,
        mob: 0.002,
        rad: 0.25,
    },
    Mode {
        f: 88.0,
        q: 35.0,
        mob: 0.010,
        rad: 0.8,
    },
    Mode {
        f: 104.0,
        q: 45.0,
        mob: 0.014,
        rad: 1.0,
    }, // the wolf mode (G#2; sources: F2–B2)
    Mode {
        f: 160.0,
        q: 35.0,
        mob: 0.006,
        rad: 0.5,
    },
];

pub fn model(kind: Inst) -> Model {
    match kind {
        Inst::Violin => Model {
            kind,
            open: [55, 62, 69, 76],
            lo: 55,
            hi: 100,
            hair_m: 0.65,
            z: [0.30, 0.22, 0.17, 0.15],
            t60_open: [1.6, 1.4, 1.2, 1.0],
            disp: [-0.05, -0.04, -0.03, -0.02],
            tors_ratio: 4.0,
            sig_modes: &VIOLIN_MODES,
            modal_top: 1500.0,
            wolf_mode: 4,
            // round 3: bridge hill and dense part tuned to the long-term spectrum of the VSCO solo violin (within
            // ±3 dB from 2.5 to 6.4 kHz); the literature puts the hill at 2.4–2.7 kHz, the recording adds mic and room
            hill: (3500.0, 1.12, 13.0),
            dense: (1300.0, 0.030),
            dense_tilt: 0.4,
            dense_lp: 5000.0,
            vib_cents: 25.0,
            mob_scale: 1.0,
            max_pos: [12, 12, 12, 24],
        },
        Inst::Viola => Model {
            kind,
            open: [48, 55, 62, 69],
            lo: 48,
            hi: 88,
            hair_m: 0.65,
            z: [0.45, 0.33, 0.25, 0.19],
            t60_open: [2.0, 1.7, 1.4, 1.2],
            disp: [-0.07, -0.05, -0.04, -0.03],
            tors_ratio: 4.0,
            sig_modes: &VIOLA_MODES,
            modal_top: 1300.0,
            wolf_mode: 4,
            // round 3: halfway between the old values and the violin's new ones (no viola reference)
            hill: (2900.0, 1.2, 10.0),
            dense: (1100.0, 0.035),
            dense_tilt: 0.2,
            dense_lp: 5500.0,
            vib_cents: 28.0,
            mob_scale: 1.0,
            max_pos: [12, 12, 12, 19],
        },
        Inst::Cello => Model {
            kind,
            open: [36, 43, 50, 57],
            lo: 36,
            hi: 81,
            hair_m: 0.62,
            z: [1.40, 1.00, 0.75, 0.60],
            t60_open: [4.0, 3.5, 3.0, 2.5],
            disp: [-0.12, -0.09, -0.07, -0.05],
            tors_ratio: 3.5,
            sig_modes: &CELLO_MODES,
            modal_top: 1000.0,
            wolf_mode: 4,
            hill: (1400.0, 1.2, 6.0),
            dense: (700.0, 0.045),
            dense_tilt: 0.0,
            dense_lp: 6000.0,
            vib_cents: 32.0,
            mob_scale: 1.0,
            max_pos: [12, 12, 12, 24],
        },
        Inst::Bass => Model {
            kind,
            open: [28, 33, 38, 43],
            lo: 28,
            hi: 67,
            hair_m: 0.55,
            z: [3.5, 2.8, 2.2, 1.7],
            // round 3: doubled (and the 4 kHz T60 tripled) so that the pizzicato decays like the VSCO bass (T60 ≈ 1.7 s
            // per note; the model had 0.6 s)
            t60_open: [16.0, 14.0, 12.0, 10.0],
            disp: [-0.20, -0.16, -0.12, -0.10],
            tors_ratio: 3.0,
            sig_modes: &BASS_MODES,
            modal_top: 700.0,
            wolf_mode: 4,
            hill: (900.0, 1.1, 5.0),
            dense: (500.0, 0.060),
            dense_tilt: 0.0,
            dense_lp: 6000.0,
            vib_cents: 38.0,
            mob_scale: 1.0,
            max_pos: [12, 12, 12, 24],
        },
    }
}

impl Model {
    /// T60 at 4 kHz of the open string (s) per string type, and the factor for a fingered string.
    pub fn t60_hi(&self, st: StringType, s: usize) -> (f32, f32) {
        let base = match self.kind {
            // chosen in the spike's Schelleng sweeps (most attacks reaching Helmholtz motion)
            // round 3: violin ×2 and viola ×1.5 for the brightness of the recordings
            Inst::Violin => 0.16,
            Inst::Viola => 0.18,
            Inst::Cello => 0.20,
            Inst::Bass => 0.72,
        };
        let k = match st {
            StringType::Gut => 0.7,
            StringType::Synthetic => 1.0,
            StringType::Steel => 1.4,
        };
        // the violin E string is steel in every set
        let k = if self.kind == Inst::Violin && s == 3 {
            1.4
        } else {
            k
        };
        let fing = match st {
            StringType::Gut => 0.6,
            _ => 0.7,
        };
        (base * k, fing)
    }
}
