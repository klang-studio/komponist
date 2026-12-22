use super::*;
use assert_no_alloc::assert_no_alloc;
#[test]
fn contracts() {
    use komponist_device_core::testing::{
        assert_processor_does_not_allocate, assert_spec_contract,
    };
    assert_spec_contract(&SPEC, 1);
    assert_processor_does_not_allocate(&SPEC, |values| {
        komponist_device_core::InternalProcessor::from_dsp(&SPEC, values, dsp())
    });
}
#[test]
fn preset_features_and_block_independence() {
    use komponist_device_core::testing::features;
    let mut synth = dsp();
    synth.activate(48000.);
    let mut measured = Vec::new();
    for (i, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(i).unwrap();
        for (index, value) in values.iter().copied().enumerate() {
            synth.set_param(index, value);
        }
        let key = if i >= 9 { 28 } else { 64 };
        let mut render = |block| {
            let mut out = [vec![0.; 24000], vec![0.; 24000]];
            let [l, r] = &mut out;
            assert_no_alloc(|| {
                synth.reset();
                synth.note_on(key, 94);
                for (left, right) in l[..12000]
                    .chunks_mut(block)
                    .zip(r[..12000].chunks_mut(block))
                {
                    synth.process([&[]; 2], [left, right]);
                }
                synth.note_off(key);
                for (left, right) in l[12000..]
                    .chunks_mut(block)
                    .zip(r[12000..].chunks_mut(block))
                {
                    synth.process([&[]; 2], [left, right]);
                }
            });
            out
        };
        let audio = render(256);
        assert!(
            audio.iter().flatten().any(|v| v.abs() > 1e-6),
            "{}",
            preset.name
        );
        assert!(
            audio.iter().flatten().all(|v| v.abs() < 1.),
            "{} overloads the output",
            preset.name
        );
        let other = render(73);
        assert!(audio == other, "{} depends on host block size", preset.name);
        let windows = [
            ("attack", 0..4800),
            ("body", 4800..12000),
            ("release", 12000..24000),
        ];
        measured.push((
            preset.name.to_owned(),
            features::instrument_measure(&audio, 48000., &windows),
        ));
    }
    features::check(
        env!("CARGO_PKG_NAME"),
        &features::reference(env!("CARGO_MANIFEST_DIR")),
        measured,
    );
}
fn set(s: &mut Pick, id: &str, value: f64) {
    let wire = SPEC
        .params()
        .iter()
        .position(|p| p.id.as_str() == id)
        .unwrap();
    s.set_param(wire, value);
}
#[test]
fn assigned_wire_blocks() {
    let mut expected = (0..=0)
        .chain(192..=208)
        .chain(1..=11)
        .chain(64..=67)
        .chain(69..=78)
        .chain(128..=133);
    for i in 0..SPEC.params().len() {
        assert_eq!(Some(device::wire(i).unwrap() as usize), expected.next());
    }
    assert_eq!(expected.next(), None);
}
#[test]
fn performance_is_allocation_free() {
    let mut s = Pick::new();
    for sr in [48000., 44100., 96000., 8000., 384000.] {
        assert_no_alloc(|| {
            s.activate(sr);
            let mut l = [0.; 2048];
            let mut r = [0.; 2048];
            set(&mut s, "strum", 1.);
            set(&mut s, "let_ring", 0.);
            s.set_transport(Some(0.5));
            for build in [0., 1., 2., 0.] {
                set(&mut s, "build", build);
                for key in [40, 47, 52, 55, 59, 64] {
                    s.note_on_with_id(key, 112, Some(key as u32), Some(2));
                }
                s.process([&[]; 2], [&mut l, &mut r]);
                assert!(l.iter().chain(&r).all(|x| x.is_finite()));
                s.controller(2, 64, 127);
                s.note_off_with_id(40, Some(40), Some(2));
                s.pitch_bend(1.);
                s.mod_wheel(0.7);
                s.note_on(19, 100);
                s.note_on(66, 92);
                s.process([&[]; 2], [&mut l, &mut r]);
                s.controller(2, 64, 0);
                s.choke_note(Some(66), None, None);
                s.note_on(12, 99);
            }
            s.reset();
        });
    }
}
#[test]
fn first_attack_survives_every_sleep_check_offset() {
    let mut s = Pick::new();
    set(&mut s, "variation", 0.);
    set(&mut s, "resonance", 0.);
    for offset in 0..64 {
        s.reset();
        let mut l = [0.; 1600];
        let mut r = l;
        s.process([&[]; 2], [&mut l[..offset], &mut r[..offset]]);
        s.note_on(40, 24);
        s.process([&[]; 2], [&mut l, &mut r]);
        assert!(l[650..].iter().any(|x| x.abs() > 1e-5), "offset {offset}");
    }
}
fn render(attack: Attack, v: u8, point: f32, bend: f32, steel: bool) -> Vec<f32> {
    let mut p = Params::defaults();
    p.0[W::Point as usize] = point;
    p.0[W::Build as usize] = if steel { 1. } else { 0. };
    let mut s = string::StringVoice::new(
        if steel {
            builds::STEEL[5]
        } else {
            builds::CLASSICAL[5]
        },
        !steel,
    );
    s.start(
        excite::Strike {
            key: 64,
            fret: 0,
            velocity: v,
            attack,
            offset: 0.,
            second: false,
        },
        &p,
    );
    let pitch = (-bend_cents(Build::Steel, bend, 2) / 1200.).exp2();
    (0..384000).map(|i| s.tick(0., pitch, 0., i)).collect()
}
const E4: f64 = 329.6275569;
const NORMAL: Attack = Attack::Pluck(Articulation::Normal);
// Peak of the Hann-windowed FFT, with parabolic interpolation in log magnitude.
fn pitch(x: &[f32], expected: f64) -> f64 {
    let n = 65536;
    let fft = realfft::RealFftPlanner::<f64>::new().plan_fft_forward(n);
    let mut buf = fft.make_input_vec();
    let mut bins = fft.make_output_vec();
    for (i, &sample) in x.iter().enumerate() {
        buf[i] = sample as f64 * (1. - (std::f64::consts::TAU * i as f64 / x.len() as f64).cos());
    }
    fft.process(&mut buf, &mut bins).unwrap();
    let hz = FS as f64 / n as f64;
    let center = (expected / hz).round() as usize;
    let mag = |i: usize| bins[i].norm().ln();
    let i = (center - 12..=center + 12)
        .max_by(|&a, &b| mag(a).total_cmp(&mag(b)))
        .unwrap();
    let delta = 0.5 * (mag(i - 1) - mag(i + 1)) / (mag(i - 1) - 2. * mag(i) + mag(i + 1));
    1200. * (((i as f64 + delta) * hz) / expected).log2()
}
#[test]
fn tuning_and_wheel() {
    for bend in [0., 1.] {
        let s = render(NORMAL, 38, 100., bend, false);
        let cents = pitch(&s[9600..33600], E4 * 2f64.powf(bend as f64 / 6.));
        assert!(cents.abs() < 1. + bend as f64, "bend {bend}: {cents} cents");
    }
}
fn power(x: &[f32]) -> f64 {
    x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64
}
#[test]
fn damping_and_hammer() {
    let normal = render(NORMAL, 90, 110., 0., false);
    let mute = render(Attack::Pluck(Articulation::PalmMute), 90, 110., 0., false);
    let hammer = render(Attack::Hammer, 90, 110., 0., false);
    let t60 = |x: &[f32]| {
        let peak = x.chunks(480).map(power).fold(0., f64::max);
        x.chunks(480).rposition(|w| power(w) > peak * 1e-6).unwrap()
    };
    assert!(
        t60(&mute) * 3 < t60(&normal),
        "{} vs {}",
        t60(&mute),
        t60(&normal)
    );
    assert!(power(&hammer[..1200]) < power(&normal[..1200]));
}
#[test]
fn attack_tension_depends_on_velocity() {
    for v in [22, 120] {
        let x = render(NORMAL, v, 90., 0., true);
        let delta = pitch(&x[300..2700], E4) - pitch(&x[9900..12300], E4);
        if v == 22 {
            assert!(delta.abs() < 1., "soft {delta}");
        } else {
            assert!(delta > 1., "hard {delta}");
        }
    }
}
fn partial(x: &[f32], n: u32) -> f64 {
    let mut re = 0.;
    let mut im = 0.;
    for (i, &v) in x.iter().enumerate() {
        let phase = std::f64::consts::TAU * i as f64;
        let a = v as f64 * (1. - (phase / x.len() as f64).cos());
        let (s, c) = (phase * E4 * n as f64 / FS as f64).sin_cos();
        re += a * c;
        im += a * s;
    }
    re * re + im * im
}
#[test]
fn pluck_position_notches_the_fifth() {
    let a = render(NORMAL, 64, 130., 0., false);
    let b = render(NORMAL, 64, 90., 0., false);
    let db = 10. * (partial(&a[1200..6000], 5) / partial(&b[1200..6000], 5)).log10();
    assert!(db < -18., "{db} dB");
}
#[test]
fn twelfth_fret_rejects_odd_partials() {
    let a = render(Attack::Pluck(Articulation::Harmonic), 70, 100., 0., false);
    let band = |first| {
        (first..=10)
            .step_by(2)
            .map(|n| partial(&a[3000..9000], n))
            .sum::<f64>()
    };
    let db = 10. * (band(1) / band(2)).log10();
    assert!(db < -30., "{db} dB");
}
#[test]
fn transport_drives_the_actual_stroke_and_pending_notes_can_be_choked() {
    for (beats, c) in [(0., 0), (0.5, 5)] {
        let mut s = Pick::new();
        s.set_transport(Some(beats));
        s.note_on_with_id(40, 100, Some(7), Some(2));
        s.note_on_with_id(64, 100, Some(8), Some(2));
        s.process([&[]; 2], [&mut [0.; 1], &mut [0.; 1]]);
        let mut live = [0.; 16];
        s.tap.read_latest(&mut live).unwrap();
        assert_eq!(live[12], c as f32 + 1.);
        s.choke_note(None, Some(if c == 0 { 8 } else { 7 }), Some(2));
        s.process([&[]; 2], [&mut [0.; 2000], &mut [0.; 2000]]);
        s.tap.read_latest(&mut live).unwrap();
        assert_eq!(live[12], c as f32 + 1.);
        assert!(live[c + 6] > 0.);
    }
}
#[test]
fn electric_rhythm_presets_alternate_strokes_on_sixteenths() {
    for name in ["Clean Funk", "Crunch Rhythm"] {
        for (beat, first, last) in [(0., 1., 6.), (0.25, 6., 1.)] {
            let mut s = instrument(name);
            s.set_transport(Some(beat));
            s.note_on(40, 100);
            s.note_on(64, 100);
            let mut live = [0.; 16];
            for (frames, expected) in [(1, first), (2000, last)] {
                let mut l = [0.; 2000];
                let mut r = l;
                s.process([&[]; 2], [&mut l[..frames], &mut r[..frames]]);
                s.tap.read_latest(&mut live).unwrap();
                assert_eq!(live[12], expected, "{name} at beat {beat}");
            }
        }
    }
}

#[test]
fn build_change_fades_for_twenty_ms_and_starts_the_octave_course() {
    let mut s = Pick::new();
    s.note_on(40, 100);
    s.process([&[]; 2], [&mut [0.; 1000], &mut [0.; 1000]]);
    set(&mut s, "build", 2.);
    s.note_on(40, 100);
    for gain in [0.5, 1.] {
        s.process([&[]; 2], [&mut [0.; 480], &mut [0.; 480]]);
        let [old, _, new, ..] = &s.engine.guitars;
        assert!((old.gain + gain - 1.).abs() < 1e-4);
        assert!((new.gain - gain).abs() < 1e-4);
    }
    let strings = &s.engine.guitars[2].strings;
    assert!(strings[0].level() > 0. && strings[6].level() > 0.);
}
#[test]
fn paired_activity_reports_each_sounding_string_independently() {
    for silent in [0, 6] {
        let mut s = instrument("Twelve-String Jangle");
        set(&mut s, "window", 0.);
        play(&mut s, 40, 4800);
        let now = s.engine.now();
        let g = &mut s.engine.guitars[2];
        let frame = g.motion.frame(&g.strings, now);
        assert_eq!(&frame[14..], &[1., 1.]);
        g.strings[silent].reset();
        let frame = g.motion.frame(&g.strings, now);
        assert!(frame[6] > 1e-7);
        assert_eq!(
            &frame[14..],
            if silent == 0 { &[0., 1.] } else { &[1., 0.] }
        );
    }
}
#[test]
fn bridge_only_drives_free_strings() {
    for resonance in [0., 1.] {
        let mut s = Pick::new();
        set(&mut s, "resonance", resonance);
        s.note_on(40, 100);
        s.process([&[]; 2], [&mut [0.; 2048], &mut [0.; 2048]]);
        let strings = &s.engine.guitars[0].strings;
        assert!(strings[0].level() > 0.);
        assert_eq!(strings[1..].iter().any(|s| s.level() > 0.), resonance > 0.);
    }
}

fn instrument(name: &str) -> Pick {
    let mut s = Pick::new();
    let index = SPEC.presets().iter().position(|p| p.name == name).unwrap();
    for (i, v) in SPEC.preset_values(index).unwrap().into_iter().enumerate() {
        s.set_param(i, v);
    }
    s.activate(48000.);
    s
}
fn play(s: &mut Pick, key: u8, n: usize) -> Vec<f32> {
    let mut l = vec![0.; n];
    let mut r = l.clone();
    s.note_on(key, 95);
    s.process([&[]; 2], [&mut l, &mut r]);
    assert!(l.iter().all(|v| v.is_finite()));
    l
}
fn upper_fraction(x: &[f32]) -> f64 {
    let mut fft = realfft::RealFftPlanner::<f64>::new();
    let fft = fft.plan_fft_forward(x.len());
    let mut buf = fft.make_input_vec();
    let mut bins = fft.make_output_vec();
    for (i, &sample) in x.iter().enumerate() {
        buf[i] = sample as f64 * (1. - (std::f64::consts::TAU * i as f64 / x.len() as f64).cos());
    }
    fft.process(&mut buf, &mut bins).unwrap();
    let total = bins.iter().map(|b| b.norm_sqr()).sum::<f64>();
    bins[x.len() / 24..]
        .iter()
        .map(|b| b.norm_sqr())
        .sum::<f64>()
        / total
}
#[test]
fn flatwound_loses_upper_partials_faster() {
    let ratio = |flat| {
        let mut s = instrument("Plectrum Bass");
        set(&mut s, "output", 0.);
        set(&mut s, "noises", 0.);
        set(&mut s, "winding", flat);
        let x = play(&mut s, 28, 14400);
        upper_fraction(&x[9600..]) / upper_fraction(&x[..4800])
    };
    let round = ratio(0.);
    let flat = ratio(1.);
    assert!(flat < round * 0.5, "flat {flat}, round {round}");
}
#[test]
fn the_bridge_is_brighter_than_the_neck() {
    let brightness = |pos| {
        let mut s = instrument("Clean Funk");
        set(&mut s, "pickup_select", pos);
        set(&mut s, "amp_off", 1.);
        set(&mut s, "noises", 0.);
        upper_fraction(&play(&mut s, 40, 9600))
    };
    let neck = brightness(0.);
    let bridge = brightness(4.);
    assert!(neck < bridge, "neck {neck}, bridge {bridge}");
}
#[test]
fn direct_bypasses_the_entire_amp_and_cabinet() {
    let mut s = instrument("Direct");
    let first = play(&mut s, 52, 8192);
    s.reset();
    set(&mut s, "amp", 2.);
    set(&mut s, "gain", 1.);
    set(&mut s, "cabinet", 2.);
    set(&mut s, "mic_axis", 1.);
    assert_eq!(play(&mut s, 52, 8192), first);
    s.reset();
    set(&mut s, "amp_off", 0.);
    assert_ne!(play(&mut s, 52, 8192), first);
}
#[test]
fn bass_mix_aligns_the_direct_signal_to_the_amp() {
    let render = |mode| {
        let mut s = instrument("Plectrum Bass");
        set(&mut s, "noises", 0.);
        set(&mut s, "output", mode);
        play(&mut s, 28, 8192)
            .into_iter()
            // Undo the linear output trim before inverting the amp saturation.
            .map(|x| {
                assert!(x.abs() < 0.8);
                (x / 2.0).atanh()
            })
            .collect::<Vec<_>>()
    };
    let di = render(0.);
    let amp = render(1.);
    let mix = render(2.);
    assert_ne!(di, amp);
    for ((d, a), m) in di.iter().zip(&amp[15..]).zip(&mix[15..]) {
        assert!((m - 0.5 * (d + a)).abs() < 1e-5);
    }
}

#[test]
fn opening_low_e_survives_the_pick_click_at_every_sleep_offset() {
    let mut s = instrument("Plectrum Bass");
    for offset in 0..64 {
        s.reset();
        let mut silence = [0.; 64];
        let mut r = silence;
        s.process([&[]; 2], [&mut silence[..offset], &mut r[..offset]]);
        let x = play(&mut s, 28, 14400);
        for part in x[2400..].chunks(2400) {
            assert!(power(part) > 1e-6, "offset {offset}");
        }
    }
}
#[test]
fn model_switches_and_amp_edits_are_realtime_safe() {
    let mut s = instrument("Clean Funk");
    let mut l = [0.; 3072];
    let mut r = l;
    for model in [2., 0., 1., 2., 1., 0.] {
        assert_no_alloc(|| {
            set(&mut s, "model", model);
            set(&mut s, "bass_build", 1.);
            for kind in [0., 1., 2.] {
                set(&mut s, "amp", kind);
                set(&mut s, "cabinet", kind);
                set(&mut s, "gain", kind / 2.);
                set(&mut s, "bass", kind / 2.);
                set(&mut s, "pickup_type", kind / 2.);
                set(&mut s, "tone", kind / 2.);
                set(&mut s, "output", kind);
                s.note_on(if model == 2. { 23 } else { 40 }, 95);
                s.process([&[]; 2], [&mut l, &mut r]);
            }
        });
        assert!(power(&l[1000..]) > 1e-8);
    }
}
#[test]
#[ignore = "measure the actual Lead path in a release build"]
fn lead_cpu() {
    for bpm in [150, 120] {
        let mut s = instrument("Singing Lead");
        set(&mut s, "cabinet", 2.);
        if bpm == 150 {
            // Reproduce the #611 sixteenth-note run on the lower three strings.
            for (k, v) in [
                ("cabinet", 2.),
                ("pickup_select", 4.),
                ("tone", 1.),
                ("gain", 0.8),
                ("bass", 0.5),
                ("mid", 0.5),
                ("treble", 0.5),
            ] {
                set(&mut s, k, v);
            }
        }
        s.set_tempo(bpm as f64);
        let (notes, blocks, gate) = if bpm == 150 {
            (80, 20, 18)
        } else {
            (64, 25, 25)
        };
        let mut l = [0.; 240];
        let mut r = l;
        let mut costs = [0.; 7];
        for cost in &mut costs {
            let now = std::time::Instant::now();
            let mut energy = 0.;
            for note in 0..notes {
                let key = if bpm == 150 {
                    [40, 43, 45, 47, 50, 52, 47, 45][note % 8] + 5 * ((note / 32) % 2) as u8
                } else {
                    [64, 67, 71, 74, 76, 79, 81, 76][note % 8]
                };
                s.note_on(key, if bpm == 150 { 102 } else { 98 });
                for block in 1..=blocks {
                    s.process([&[]; 2], [&mut l, &mut r]);
                    std::hint::black_box(&l);
                    if block == gate {
                        s.note_off(key);
                    }
                }
                energy += power(&l);
            }
            *cost = now.elapsed().as_secs_f64() * 100. / 8.;
            assert!(energy > 0.001);
        }
        costs.sort_by(f64::total_cmp);
        println!(
            "Lead 4x, 4x12, 48 kHz, sixteenths at {bpm} BPM: {:.3}% of one core",
            costs[3]
        );
    }
}

#[test]
fn muted_unison_partner_waits_for_the_second_stroke() {
    let mut s = Pick::new();
    set(&mut s, "build", 2.);
    let g = &mut s.engine.guitars[2];
    g.event(
        fretboard::Timed {
            at_us: 0,
            course: 5,
            event: fretboard::Event::Muted { velocity: 100 },
        },
        &s.engine.p,
    );
    let onset = |voice: &mut string::StringVoice| {
        (0..512)
            .find(|&frame| voice.tick(0., 1., 0., frame) != 0.)
            .unwrap()
    };
    let primary = onset(&mut g.strings[5]);
    let partner = onset(&mut g.strings[11]);
    assert!(partner.abs_diff(primary + 96) <= 2);
    for frame in 512..24000 {
        g.tick(&s.engine.p, 1., frame);
    }
    assert!(!g.strings[5].played && !g.strings[11].played);
}

#[test]
fn released_and_choked_pairs_return_to_capo_after_the_tail() {
    for choke in [true, false] {
        let mut s = Pick::new();
        set(&mut s, "build", 2.);
        set(&mut s, "capo", 2.);
        set(&mut s, "capo_on", 1.);
        set(&mut s, "strum", 0.);
        set(&mut s, "let_ring", 1.);
        let periods = [0, 6].map(|i| s.engine.guitars[2].strings[i].period());
        s.note_on(44, 100);
        s.flush();
        let mut deadline = s.engine.board.deadline();
        for _ in 0..2048 {
            s.engine.tick(&mut deadline);
        }
        if choke {
            s.choke_note(Some(44), None, None);
        } else {
            s.note_off(44);
            for _ in 0..48000 {
                s.engine.tick(&mut deadline);
            }
            assert!(s.engine.guitars[2].strings[0].played);
            set(&mut s, "let_ring", 0.);
            assert!(s.engine.guitars[2].strings[0].played);
            assert_no_alloc(|| {
                for _ in 0..48000 {
                    s.engine.tick(&mut deadline);
                }
            });
        }
        for (i, period) in [0, 6].into_iter().zip(periods) {
            let voice = &s.engine.guitars[2].strings[i];
            assert!(!voice.played);
            assert_eq!(voice.fret, 2);
            assert_eq!(voice.period(), period);
        }
    }
}

#[test]
fn tuning_tracks_played_and_passive_strings_without_releasing_notes() {
    let mut s = Pick::new();
    set(&mut s, "strum", 0.);
    s.note_on(42, 100);
    s.flush();
    let before = [0, 1].map(|i| s.engine.guitars[0].strings[i].period());
    set(&mut s, "tuning", 460.);
    for (i, period) in before.into_iter().enumerate() {
        let voice = &s.engine.guitars[0].strings[i];
        assert_eq!(voice.played, i == 0);
        assert_eq!(voice.fret, if i == 0 { 2 } else { 0 });
        assert!((voice.period() - period * 440. / 460.).abs() < 0.001);
    }
}

#[test]
fn clearing_notes_preserves_the_host_beat() {
    let mut s = Pick::new();
    s.set_transport(Some(0.5));
    s.choke_note(None, None, None);
    assert_eq!(s.beats, Some(0.5));
    for cc in [120, 123] {
        s.controller(0, cc, 0);
        assert_eq!(s.beats, Some(0.5));
    }
    s.activate(48000.);
    assert_eq!(s.beats, None);
}

#[test]
fn bypassing_the_capo_keeps_its_position_and_bass_ignores_it() {
    let mut s = instrument("Steel Strummer");
    set(&mut s, "capo", 4.);
    assert_eq!(*s.engine.p.neck().range().start(), 40);
    set(&mut s, "capo_on", 1.);
    assert_eq!(*s.engine.p.neck().range().start(), 44);
    set(&mut s, "model", 2.);
    assert_eq!(*s.engine.p.neck().range().start(), 28);
    set(&mut s, "model", 1.);
    assert_eq!(*s.engine.p.neck().range().start(), 44);
    set(&mut s, "capo_on", 0.);
    assert_eq!(*s.engine.p.neck().range().start(), 40);
    assert_eq!(s.engine.p[W::Capo], 4.);
}

#[test]
fn instrument_output_level() {
    komponist_device_core::testing::assert_instrument_level(
        &crate::SPEC,
        crate::dsp,
        "Steel Strummer",
    );
}

#[test]
#[ignore = "same-machine DSP comparison"]
fn dsp_baseline() {
    use komponist_device_core::testing::{Effect, baseline};
    let device = Effect::new(&crate::SPEC, crate::dsp);
    baseline::report(device, "Steel Strummer", &[52, 59, 64]);
    baseline::report(device, "Crunch Rhythm", &[45, 52, 57]);
    baseline::report(device, "Finger Bass", &[33, 40]);
}
