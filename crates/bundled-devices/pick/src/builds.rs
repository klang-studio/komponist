//! T60 and dispersion are loop targets, not recordings. Classical G3/E4
//! use measured decay anchors. The octave partners and extrapolations
//! are estimates. Modal levels and Q are voicing choices, with low modes
//! anchored to the Conde and Hummingbird surveys (Pick #611).
//! Calibrated at 48 kHz in Pick #611. The dispersion coefficients sample the
//! offline fit every four frets. Reference amplitudes normalize the tension
//! glide and fret obstacle against a full-strength finger pluck.
#[derive(Clone, Copy)]
pub struct Def {
    pub key: u8,
    pub detune: f32,
    pub wound: bool,
    pub decay: f32,
    pub upper: f32,
    pub tension_ref: f32,
    pub buzz_ref: f32,
    pub sections: usize,
    pub dispersion: [f32; 7],
}
pub const CLASSICAL: [Def; 6] = [
    Def {
        key: 40,
        detune: 0.0,
        wound: true,
        decay: 7.0,
        upper: 0.6,
        tension_ref: 9.030278e-6,
        buzz_ref: 0.3228637,
        sections: 0,
        dispersion: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    Def {
        key: 45,
        detune: 0.0,
        wound: true,
        decay: 6.5,
        upper: 0.6,
        tension_ref: 1.1896502e-5,
        buzz_ref: 0.28056645,
        sections: 0,
        dispersion: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    Def {
        key: 50,
        detune: 0.0,
        wound: true,
        decay: 6.0,
        upper: 0.55,
        tension_ref: 1.4870264e-5,
        buzz_ref: 0.22650221,
        sections: 0,
        dispersion: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    Def {
        key: 55,
        detune: 0.0,
        wound: false,
        decay: 5.3,
        upper: 0.57,
        tension_ref: 1.7830907e-5,
        buzz_ref: 0.3267565,
        sections: 4,
        dispersion: [
            -0.66079533,
            -0.5753625,
            -0.48432484,
            -0.3889106,
            -0.29980958,
            -0.21661548,
            -0.14531446,
        ],
    },
    Def {
        key: 59,
        detune: 0.0,
        wound: false,
        decay: 4.7,
        upper: 0.8,
        tension_ref: 2.1046566e-5,
        buzz_ref: 0.25443944,
        sections: 4,
        dispersion: [
            -0.461839,
            -0.3687502,
            -0.27783853,
            -0.19804315,
            -0.13090111,
            -0.08002492,
            -0.04591353,
        ],
    },
    Def {
        key: 64,
        detune: 0.0,
        wound: false,
        decay: 4.1,
        upper: 1.0,
        tension_ref: 2.3519922e-5,
        buzz_ref: 0.15521066,
        sections: 2,
        dispersion: [
            -0.32198945,
            -0.23611109,
            -0.16102472,
            -0.10221574,
            -0.06058542,
            -0.033457395,
            -0.017774595,
        ],
    },
];
pub const STEEL: [Def; 6] = [
    Def {
        key: 40,
        detune: 0.0,
        wound: true,
        decay: 12.0,
        upper: 1.4,
        tension_ref: 1.0536393e-5,
        buzz_ref: 0.4772985,
        sections: 4,
        dispersion: [
            -0.85069674,
            -0.8156844,
            -0.773617,
            -0.72369444,
            -0.66186833,
            -0.57556516,
            -0.48380747,
        ],
    },
    Def {
        key: 45,
        detune: 0.0,
        wound: true,
        decay: 11.0,
        upper: 1.4,
        tension_ref: 1.363677e-5,
        buzz_ref: 0.3807588,
        sections: 4,
        dispersion: [
            -0.7336614,
            -0.6769264,
            -0.61166734,
            -0.529883,
            -0.438478,
            -0.3448761,
            -0.2569424,
        ],
    },
    Def {
        key: 50,
        detune: 0.0,
        wound: true,
        decay: 9.0,
        upper: 1.3,
        tension_ref: 1.6753878e-5,
        buzz_ref: 0.29698044,
        sections: 2,
        dispersion: [
            -0.6555464,
            -0.58743966,
            -0.49997848,
            -0.40692574,
            -0.31366795,
            -0.22824399,
            -0.15542232,
        ],
    },
    Def {
        key: 55,
        detune: 0.0,
        wound: true,
        decay: 7.0,
        upper: 1.2,
        tension_ref: 1.9203313e-5,
        buzz_ref: 0.24398999,
        sections: 2,
        dispersion: [
            -0.50130665,
            -0.40769228,
            -0.31573704,
            -0.22938065,
            -0.15669572,
            -0.09901776,
            -0.058045276,
        ],
    },
    Def {
        key: 59,
        detune: 0.0,
        wound: false,
        decay: 6.0,
        upper: 1.6,
        tension_ref: 2.149319e-5,
        buzz_ref: 0.2550511,
        sections: 4,
        dispersion: [
            -0.49436864,
            -0.4011898,
            -0.3082449,
            -0.22497961,
            -0.15264045,
            -0.09576795,
            -0.05620526,
        ],
    },
    Def {
        key: 64,
        detune: 0.0,
        wound: false,
        decay: 5.0,
        upper: 1.6,
        tension_ref: 2.2776563e-5,
        buzz_ref: 0.15548964,
        sections: 2,
        dispersion: [
            -0.31571037,
            -0.23047031,
            -0.1563862,
            -0.098749965,
            -0.058251273,
            -0.032052647,
            -0.016987119,
        ],
    },
];
pub const PARTNERS: [Def; 6] = [
    Def {
        key: 52,
        detune: 1.5,
        wound: true,
        decay: 8.0,
        upper: 1.4,
        tension_ref: 1.7906152e-5,
        buzz_ref: 0.26095355,
        sections: 2,
        dispersion: [
            -0.5664447,
            -0.48634517,
            -0.39200103,
            -0.30038807,
            -0.21682276,
            -0.14528383,
            -0.090560086,
        ],
    },
    Def {
        key: 57,
        detune: -2.0,
        wound: false,
        decay: 7.0,
        upper: 1.6,
        tension_ref: 2.119067e-5,
        buzz_ref: 0.2931456,
        sections: 4,
        dispersion: [
            -0.57753414,
            -0.4880396,
            -0.39373308,
            -0.30257848,
            -0.21950497,
            -0.14791204,
            -0.092163205,
        ],
    },
    Def {
        key: 62,
        detune: 2.5,
        wound: false,
        decay: 6.0,
        upper: 1.6,
        tension_ref: 2.2941664e-5,
        buzz_ref: 0.17547145,
        sections: 2,
        dispersion: [
            -0.36365557,
            -0.27312657,
            -0.19269226,
            -0.12674789,
            -0.07712988,
            -0.044063948,
            -0.02386076,
        ],
    },
    Def {
        key: 67,
        detune: -1.5,
        wound: false,
        decay: 5.0,
        upper: 1.7,
        tension_ref: 2.3429775e-5,
        buzz_ref: 0.14226629,
        sections: 2,
        dispersion: [
            -0.116529405,
            -0.07029683,
            -0.039647907,
            -0.0212501,
            -0.011077903,
            -0.005663021,
            -0.0028608637,
        ],
    },
    Def {
        key: 59,
        detune: 3.0,
        wound: false,
        decay: 6.0,
        upper: 1.6,
        tension_ref: 2.186742e-5,
        buzz_ref: 0.255314,
        sections: 4,
        dispersion: [
            -0.4559598,
            -0.36292398,
            -0.27242678,
            -0.19332257,
            -0.12716477,
            -0.077377826,
            -0.044220448,
        ],
    },
    Def {
        key: 64,
        detune: -3.0,
        wound: false,
        decay: 5.0,
        upper: 1.6,
        tension_ref: 2.2788929e-5,
        buzz_ref: 0.15572722,
        sections: 2,
        dispersion: [
            -0.27002683,
            -0.19035156,
            -0.12429547,
            -0.07551375,
            -0.043073773,
            -0.023136508,
            -0.012071598,
        ],
    },
];
/// A body mode: frequency (Hz), Q, level (dB) at the soundhole mic and at the 12th-fret mic.
#[derive(Clone, Copy, Debug)]
pub struct BodyMode {
    pub f: f32,
    pub q: f32,
    pub hole_db: f32,
    pub fret_db: f32,
}

pub fn modes(nylon: bool) -> Vec<BodyMode> {
    let m = |f, q, hole_db, fret_db| BodyMode {
        f,
        q,
        hole_db,
        fret_db,
    };
    let mut v = if nylon {
        vec![
            m(98.0, 18.0, 0.0, -8.0),   // T(1,1)1: air (Helmholtz) coupled with the top
            m(195.0, 28.0, -2.0, -1.0), // T(1,1)2: top fundamental
            m(232.0, 30.0, -5.0, -4.0), // T(1,1)3: back
            m(287.0, 35.0, -9.0, -7.0), // air cavity (0,1)
            m(395.0, 40.0, -7.0, -5.0), // top (1,2)
            m(455.0, 40.0, -10.0, -8.0),
            m(560.0, 45.0, -10.0, -8.0), // top (3,1)
            m(650.0, 45.0, -12.0, -10.0),
            m(790.0, 50.0, -13.0, -11.0),
            m(920.0, 50.0, -14.0, -12.0),
        ]
    } else {
        vec![
            m(102.0, 20.0, 0.0, -8.0),
            m(178.0, 30.0, -1.0, -1.0),
            m(218.0, 32.0, -4.0, -3.0),
            m(260.0, 35.0, -6.0, -5.0),
            m(370.0, 45.0, -6.0, -4.0),
            m(440.0, 45.0, -8.0, -6.0),
            m(525.0, 50.0, -8.0, -6.0),
            m(640.0, 50.0, -10.0, -8.0),
            m(730.0, 55.0, -11.0, -9.0),
            m(860.0, 55.0, -11.0, -9.0),
            m(1010.0, 60.0, -12.0, -10.0),
        ]
    };
    let mut rng = crate::dsp::Rng::new(if nylon { 11 } else { 12 });
    let target = 32;
    let mut f = v.last().unwrap().f;
    while v.len() < target {
        f *= 1.0 + 0.05 + 0.06 * rng.uni();
        if f > 1600.0 {
            break;
        }
        let lvl = -12.0 - 8.0 * (f / 1600.0) + 4.0 * rng.bi();
        v.push(m(
            f,
            45.0 + 25.0 * rng.uni(),
            lvl,
            lvl + 2.0 * rng.bi() + 1.0,
        ));
    }
    v
}
