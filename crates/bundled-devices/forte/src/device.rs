//! Factory sounds, panel and the stereo amplifier shared by the three models.
use super::{ElectricVoice, ForteProcessor, Gate};
use komponist_device_core::dsp::instrument_output;
use komponist_device_core::{
    CatalogSpec, Dsp, Preset, Spec, SpecCache,
    layout::{knob, knob_large},
};
use komponist_i18n::Lang;
use komponist_model::params::{
    ParamInfo, ParamKind, Unit,
    layout::{Cell, DeviceLayout, Page},
};
use komponist_processor::{EventKind, NOTE_ID_NONE, Processor};

pub const NAME: &str = "Forte";
pub static SPEC: Spec = Spec {
    catalog: CatalogSpec {
        id: "forte",
        name: NAME,
        name_in: Lang::device_name_forte,
        description_in: Some(Lang::device_description_forte),
        role: komponist_model::DeviceRole::Instrument,
        features: &["instrument", "piano", "stereo"],
        vendor: "komponist",
        sidechain: false,
    },
    params,
    layout,
    presets,
    cache: SpecCache::new(),
};
fn params(t: Lang) -> Vec<ParamInfo> {
    let pct = |id, name, value| {
        ParamInfo::new(id, name, ParamKind::lin(0., 1.), value).unit(Unit::Percent)
    };
    vec![
        ParamInfo::new(
            "model",
            t.forte_model(),
            ParamKind::Enum(vec![
                t.forte_tine_model().into(),
                t.forte_reed_model().into(),
                t.forte_upright_model().into(),
            ]),
            0.,
        ),
        pct("hardness", t.forte_hardness(), 0.46),
        pct("wood", t.forte_wood(), 0.0),
        pct("distance", t.forte_distance(), 0.58),
        pct("position", t.forte_position(), 0.4),
        pct("character", t.forte_character(), 0.5),
        pct("age", t.forte_age(), 0.0),
        pct("dynamics", t.forte_dynamics(), 0.5),
        pct("curve", t.forte_curve(), 0.5),
        pct("decay", t.forte_decay(), 0.5),
        pct("brightness", t.forte_brightness(), 0.5),
        pct("resonance", t.forte_resonance(), 0.5),
        pct("damper", t.forte_damper(), 0.5),
        pct("noise", t.forte_noise(), 0.0),
        pct("release", t.forte_release(), 0.5),
        pct("drive", t.forte_drive(), 0.0),
        pct("tone", t.forte_tone(), 0.5),
        pct("depth", t.forte_depth(), 0.0),
        pct("stereo", t.forte_stereo(), 0.76),
        ParamInfo::new("rate", t.forte_rate(), ParamKind::lin(0.2, 12.), 4.).unit(Unit::Hz),
        ParamInfo::new("volume", t.forte_volume(), ParamKind::lin(-60., 6.), -6.).unit(Unit::Db),
        // Upright only, from index 21 (`param::FELT`).
        pct("felt", t.forte_felt(), 0.),
        pct("spread", t.forte_spread(), 0.3),
        pct("stiffness", t.forte_stiffness(), 0.5),
        pct("coupling", t.forte_coupling(), 0.5),
        pct("body", t.forte_body(), 0.5),
        pct("warmth", t.forte_warmth(), 0.5),
        pct("width", t.forte_width(), 0.5),
        pct("tail", t.forte_tail(), 0.5),
    ]
}
fn layout(t: Lang) -> DeviceLayout {
    use komponist_model::params::layout::{CellParam, WidgetKind};
    let page = |name: &str, cells: Vec<Cell>| Page {
        name: name.into(),
        cols: 12,
        cells,
        dividers: vec![],
    };
    // The drawings are the device's canvases; the sliders beside them are slider lists, which
    // the CLAP crate fills (#585).
    let canvas = || Cell::span(0, 0, 8, 3, WidgetKind::Canvas, CellParam::None);
    DeviceLayout::paged(vec![
        page(
            t.forte_mechanism(),
            vec![
                canvas(),
                knob(8, 0, "character"),
                knob(9, 0, "age"),
                knob_large(10, 0, "volume"),
                Cell::span(8, 1, 4, 2, WidgetKind::SliderList, CellParam::None),
            ],
        ),
        page(
            t.forte_amp(),
            vec![
                canvas(),
                Cell::span(8, 0, 4, 3, WidgetKind::SliderList, CellParam::None),
            ],
        ),
    ])
}
fn presets() -> &'static [Preset] {
    static LIST: [Preset; 9] = [
        Preset::new(
            "Velvet",
            &[
                ("hardness", 0.24),
                ("wood", 0.25),
                ("distance", 0.72),
                ("position", 0.26),
                ("depth", 0.16),
                ("tone", 0.42),
            ],
        ),
        Preset::new(
            "Stage",
            &[("volume", -7.7), ("hardness", 0.65), ("drive", 0.18)],
        ),
        Preset::new(
            "Walnut",
            &[
                ("volume", -7.7),
                ("wood", 0.95),
                ("hardness", 0.73),
                ("decay", 0.28),
                ("noise", 0.15),
            ],
        ),
        Preset::new(
            "Suitcase",
            &[
                ("depth", 0.58),
                ("stereo", 1.),
                ("rate", 4.8),
                ("age", 0.35),
            ],
        ),
        Preset::new(
            "Honey",
            &[
                ("model", 1.),
                ("hardness", 0.32),
                ("depth", 0.23),
                ("stereo", 0.),
                ("drive", 0.13),
            ],
        ),
        Preset::new(
            "Bark",
            &[
                ("volume", -8.0),
                ("model", 1.),
                ("hardness", 0.85),
                ("distance", 0.22),
                ("drive", 0.57),
                ("character", 0.68),
            ],
        ),
        // The calibrated upright, a worn one and one with the practice felt down.
        Preset::new("Upright", &[("volume", -9.6), ("model", 2.)]),
        Preset::new(
            "Parlour",
            &[
                ("volume", -10.8),
                ("model", 2.),
                ("age", 0.55),
                ("spread", 0.62),
                ("hardness", 0.58),
                ("character", 0.6),
                ("noise", 0.45),
                ("warmth", 0.35),
                ("tail", 0.62),
            ],
        ),
        Preset::new(
            "Practice",
            &[
                ("volume", -2.5),
                ("model", 2.),
                ("felt", 0.75),
                ("noise", 0.3),
                ("body", 0.62),
                ("warmth", 0.3),
                ("width", 0.4),
            ],
        ),
    ];
    &LIST
}

pub fn dsp() -> Box<dyn Dsp> {
    Box::new(ForteDsp::new())
}

use komponist_processor::SampleTap;
use std::sync::Arc;

/// The stereo amplifier's settings, applied after the engine.
#[derive(Clone, Copy, Debug, Default)]
struct AmpSettings {
    drive: f32,
    tone: f32,
    depth: f32,
    stereo: f32,
    /// Tremolo rate in Hz.
    rate: f32,
    volume_db: f32,
}

#[derive(Default)]
struct ForteDsp {
    activity: Option<Arc<SampleTap>>,
    motion: crate::motion::Motion,
    patch: crate::motion::Patch,
    velocity: u8,
    energy: f32,
    engine: ForteProcessor,
    amp: AmpSettings,
    phase: f64,
    low: [f32; 2],
}
fn matches(v: &ElectricVoice, key: Option<u8>, id: Option<u32>, channel: Option<u8>) -> bool {
    key.is_none_or(|k| k == v.key)
        && id.is_none_or(|i| i == v.id)
        && channel.is_none_or(|c| c == v.channel)
}
impl ForteDsp {
    fn new() -> Self {
        Self {
            activity: Some(Arc::new(SampleTap::new(32))),
            ..Self::default()
        }
    }
}
impl Dsp for ForteDsp {
    fn tap(&self) -> Option<Arc<SampleTap>> {
        self.activity.clone()
    }
    fn activate(&mut self, rate: f32) {
        self.engine
            .activate(rate, 0)
            .expect("validated device rate");
        self.reset();
    }
    fn reset(&mut self) {
        self.engine.reset();
        self.phase = 0.;
        self.velocity = 0;
        self.energy = 0.;
        self.low = [0.; 2];
        // The engine counts strikes from 0 again; the drawn pose starts over with it.
        self.motion = crate::motion::Motion::default();
    }
    fn is_instrument(&self) -> bool {
        true
    }
    fn set_param(&mut self, index: usize, value: f64) {
        use crate::param;
        let v = value as f32;
        // The drawn pose follows the model, the velocity response and the amplifier.
        match index as u32 {
            param::MODEL => self.patch.model = value as u8,
            param::DYNAMICS => self.patch.dynamics = v,
            param::CURVE => self.patch.curve = v,
            param::DECAY => self.patch.decay = v,
            param::DEPTH => self.patch.depth = v,
            param::STEREO => self.patch.stereo = v,
            param::VOLUME => self.patch.volume = v,
            _ => {}
        }
        let amp = &mut self.amp;
        match index as u32 {
            param::DRIVE => amp.drive = v,
            param::TONE => amp.tone = v,
            param::DEPTH => amp.depth = v,
            param::STEREO => amp.stereo = v,
            param::RATE => amp.rate = v,
            param::VOLUME => amp.volume_db = v,
            _ => self.engine.set_param(index as u32, value),
        }
    }
    fn note_on(&mut self, key: u8, velocity: u8) {
        self.note_on_with_id(key, velocity, None, None);
    }
    fn note_off(&mut self, key: u8) {
        self.note_off_with_id(key, None, None);
    }
    fn note_on_with_id(&mut self, key: u8, velocity: u8, id: Option<u32>, channel: Option<u8>) {
        if velocity > 0 {
            self.velocity = velocity;
        }
        self.engine.apply(EventKind::NoteOn {
            channel: channel.unwrap_or(0),
            key,
            velocity,
            note_id: id.unwrap_or(NOTE_ID_NONE),
        });
    }
    fn note_off_with_id(&mut self, key: u8, id: Option<u32>, channel: Option<u8>) {
        self.release_note_gates(Some(key), id, channel);
    }
    fn release_note_gates(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        self.engine.upright.release(key, id, channel);
        for v in &mut self.engine.keys {
            if v.gate == Gate::Held && matches(v, key, id, channel) {
                v.gate = if self.engine.pedals[v.channel as usize] {
                    Gate::Pedal
                } else {
                    Gate::Damped
                };
            }
        }
    }
    fn choke_note(&mut self, key: Option<u8>, id: Option<u32>, channel: Option<u8>) {
        self.engine.choke(key, id, channel);
    }
    fn all_notes_off(&mut self) {
        self.engine.apply(EventKind::AllNotesOff);
    }
    fn controller(&mut self, channel: u8, cc: u8, value: u8) {
        self.engine
            .apply(EventKind::Midi([0xb0 | channel, cc, value]));
    }
    fn process(&mut self, _: [&[f32]; 2], [left, right]: [&mut [f32]; 2]) {
        self.engine.render(left, right);
        let AmpSettings {
            drive,
            tone,
            depth,
            stereo,
            rate,
            volume_db: db,
        } = self.amp;
        let gain = 10f32.powf(db / 20.);
        let pole = 1. - (-std::f32::consts::TAU * 850. / self.engine.rate as f32).exp();
        // Tone and drive work on each channel; the electric models feed both
        // the same signal, the Upright its stereo image.
        let stage = |low: &mut f32, x: f32| {
            *low += pole * (x - *low);
            let x = x + (tone - 0.5) * 1.8 * (x - *low);
            gain * x * (1. + drive * 2.) / (1. + drive * 6. * x.abs())
        };
        // The drawn energy follows the louder side: tremolo and stereo can move them apart.
        let mut peak = 0.0_f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let [low_l, low_r] = &mut self.low;
            let (yl, yr) = (stage(low_l, *l), stage(low_r, *r));
            let trem = |angle: f64| 1. - depth * 0.5 * (1. - angle.sin() as f32);
            *l = instrument_output(yl * trem(self.phase), 2.0);
            *r = instrument_output(
                yr * trem(self.phase + std::f64::consts::PI * f64::from(stereo)),
                2.0,
            );
            peak = peak.max(l.abs()).max(r.abs());
            self.phase = (self.phase + std::f64::consts::TAU * f64::from(rate) / self.engine.rate)
                % std::f64::consts::TAU;
        }
        // The pose's state follows every block, observed or not, so a canvas that comes back
        // shows the action as it is now; the frame itself is made only for a watcher.
        let dt = left.len() as f64 / self.engine.rate;
        self.energy = (self.energy * (-12. * dt as f32).exp())
            .max(peak * 6.)
            .min(1.);
        if self.energy < 0.001 {
            self.energy = 0.;
        }
        let upright = self.engine.upright_state();
        let open = upright.open || self.engine.keys.iter().any(|key| key.gate != Gate::Damped);
        let held = upright.held || self.engine.keys.iter().any(|key| key.gate == Gate::Held);
        let pedal = self.engine.pedals.contains(&true);
        self.motion.advance(&crate::motion::Block {
            seconds: dt as f32,
            serial: self.engine.order,
            velocity: f32::from(self.velocity) / 127.,
            open,
            held,
            pedal,
            energy: self.energy,
            phase: (self.phase / std::f64::consts::TAU) as f32,
            key: self.engine.last_key(),
        });
        if let Some(tap) = &self.activity
            && tap.begin(left.len())
        {
            let pose = self.motion.frame(&self.patch);
            let mut frame = [0.; crate::motion::FRAME];
            for (slot, value) in frame.iter_mut().zip(pose) {
                *slot = if value.is_finite() { value } else { 0. };
            }
            tap.push(&frame);
        }
        for low in &mut self.low {
            if low.abs() < 1e-20 {
                *low = 0.;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use komponist_device_core::{DeviceNote, dispatch_note};
    #[test]
    fn the_drawn_energy_follows_a_signal_on_the_right_alone() {
        let mut piano = ForteDsp::new();
        piano.activate(48000.);
        // Full tremolo depth, opposite on the two sides: one side all but silent at times.
        piano.set_param(crate::param::DEPTH as usize, 1.);
        piano.set_param(crate::param::STEREO as usize, 1.);
        piano.set_param(crate::param::RATE as usize, 0.5);
        piano.phase = std::f64::consts::FRAC_PI_2 * 3.;
        piano.note_on(60, 120);
        let (mut left, mut right) = ([0.; 128], [0.; 128]);
        piano.process([&[]; 2], [&mut left, &mut right]);
        let peak = |side: &[f32]| side.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(
            peak(&left) < peak(&right) * 0.1,
            "the left side is near its trough"
        );
        assert!(
            piano.energy >= (peak(&right) * 6.).min(1.) - 1e-6,
            "{}",
            piano.energy
        );
    }

    #[test]
    fn a_canvas_that_comes_back_sees_the_action_as_it_is_now() {
        use crate::motion::{FRAME, channel};
        let mut piano = ForteDsp::new();
        piano.activate(48000.);
        let tap = piano.tap().unwrap();
        let block =
            |piano: &mut ForteDsp| piano.process([&[]; 2], [&mut [0.; 128], &mut [0.; 128]]);
        // Struck while watched, then out of view for two seconds.
        tap.want_frames(1 << 20);
        piano.note_on(60, 100);
        block(&mut piano);
        block(&mut piano);
        piano.note_off(60);
        tap.want_frames(0);
        for _ in 0..750 {
            block(&mut piano);
        }
        // Back in view: the hammer rests and nothing glows any more.
        tap.want_frames(1 << 20);
        block(&mut piano);
        let mut frame = [0.; FRAME];
        tap.read_latest(&mut frame).unwrap();
        assert!(frame[channel::LIFT] < 1e-3, "{frame:?}");
        assert!(frame[channel::HAMMER] < 1e-3, "{frame:?}");
        assert_eq!(frame[channel::GLOW], 0., "{frame:?}");
    }

    #[test]
    fn a_strike_right_after_a_reset_throws_the_hammer_again() {
        use crate::motion::{FRAME, channel};
        let mut piano = ForteDsp::new();
        piano.activate(48000.);
        let tap = piano.tap().unwrap();
        tap.want_frames(1 << 20);
        let render = |piano: &mut ForteDsp| {
            piano.process([&[]; 2], [&mut [0.; 128], &mut [0.; 128]]);
            let mut frame = [0.; FRAME];
            tap.read_latest(&mut frame).unwrap();
            frame[channel::LIFT]
        };
        piano.note_on(60, 96);
        render(&mut piano);
        let thrown = render(&mut piano);
        assert!(thrown > 0.);
        // The engine counts strikes from 0 again after a reset; the next strike still counts.
        piano.reset();
        piano.note_on(60, 96);
        render(&mut piano);
        assert_eq!(render(&mut piano), thrown);
    }

    #[test]
    fn action_follows_strikes_and_sustain_only_while_observed() {
        let mut piano = ForteDsp::new();
        piano.activate(48000.);
        let tap = piano.tap().unwrap();
        let render = |piano: &mut ForteDsp| {
            assert_no_alloc::assert_no_alloc(|| {
                piano.process([&[]; 2], [&mut [0.; 128], &mut [0.; 128]])
            })
        };
        render(&mut piano);
        assert_eq!(tap.written(), 0);
        tap.want_frames(1024);
        piano.note_on(60, 96);
        piano.controller(0, 64, 127);
        piano.note_off(60);
        render(&mut piano);
        use crate::motion::{FRAME, channel};
        let mut frame = [0.; FRAME];
        tap.read_latest(&mut frame).unwrap();
        // The strike starts the hammer's clock and the sustained damper opens.
        assert_eq!(frame[channel::LIFT], 0.);
        let opening = frame[channel::DAMPER];
        assert!(opening > 0.);
        render(&mut piano);
        tap.read_latest(&mut frame).unwrap();
        let thrown = frame[channel::LIFT];
        assert!(thrown > 0.);
        assert!(frame[channel::DAMPER] > opening);
        let open = frame[channel::DAMPER];
        piano.controller(0, 64, 0);
        render(&mut piano);
        tap.read_latest(&mut frame).unwrap();
        assert!(frame[channel::DAMPER] < open);
        // A new strike throws the hammer from the start again.
        piano.note_on(60, 72);
        render(&mut piano);
        render(&mut piano);
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(frame[channel::LIFT], thrown);
    }

    #[test]
    fn pedal_wildcards_and_stereo_amp_are_realtime_safe() {
        let mut piano = ForteDsp::default();
        piano.activate(48000.);
        for (index, value) in SPEC.preset_values(3).unwrap().into_iter().enumerate() {
            piano.set_param(index, value);
        }
        let mut l = [0.; 512];
        let mut r = [0.; 512];
        assert_no_alloc::assert_no_alloc(|| {
            for ch in [0, 1] {
                dispatch_note(
                    &mut piano,
                    DeviceNote::On {
                        channel: Some(ch),
                        key: 60,
                        note_id: Some(ch.into()),
                        velocity: 96,
                    },
                );
            }
            dispatch_note(&mut piano, DeviceNote::Midi([0xb1, 64, 127]));
            dispatch_note(
                &mut piano,
                DeviceNote::ReleaseGates {
                    channel: None,
                    key: Some(60),
                    note_id: None,
                },
            );
            assert!(piano.engine.keys[0].gate == Gate::Damped);
            assert!(piano.engine.keys[1].gate == Gate::Pedal);
            piano.process([&[0.; 512]; 2], [&mut l, &mut r]);
            dispatch_note(
                &mut piano,
                DeviceNote::Choke {
                    channel: None,
                    key: None,
                    note_id: Some(0),
                },
            );
            assert_eq!(piano.engine.active_voices(), 1);
            dispatch_note(&mut piano, DeviceNote::Midi([0xb1, 121, 0]));
            assert!(piano.engine.keys[0].gate == Gate::Damped);
            piano.reset();
        });
        assert_ne!(l, r);
        assert_eq!(piano.engine.active_voices(), 0);
    }
}
