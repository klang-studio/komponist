//! Host-facing event collection, parameter ownership and model transitions.
use crate::{
    Articulation as Art, Model as Kind, Release as Ending, SPEC, StringType,
    device::{self, Wire},
    dsp::{Biquad, Kind as Filter},
    output::{Converter, Room},
    player::{Params, ensemble::Desk},
};
use komponist_device_core::dsp::instrument_output;
use komponist_device_core::{Dsp, INITIAL_RATE, SAMPLE_RATES};
const FADE: usize = crate::SAMPLE_RATE as usize / 50; // 20 ms at the instrument rate
const MODELS: [Kind; 4] = [Kind::Violin, Kind::Viola, Kind::Cello, Kind::Bass];

pub fn dsp() -> Box<dyn Dsp> {
    Box::new(Processor::new())
}

struct Patch {
    params: Params,
    model: Kind,
    duo: bool,
    width: f32,
    volume: f32,
    keys: bool,
    range: f32,
    sync: u8,
    noise: f32,
    strings: StringType,
    mute: bool,
    resonance: f32,
    wolf: f32,
    tilt: f32,
    room: f32,
}
impl Default for Patch {
    fn default() -> Self {
        Self {
            params: Params::default(),
            model: Kind::Violin,
            duo: false,
            width: 1.,
            volume: 1.,
            keys: false,
            range: 2.,
            sync: 0,
            noise: 1.,
            strings: StringType::Synthetic,
            mute: false,
            resonance: 1.,
            wolf: 0.2,
            tilt: 0.,
            room: 1.,
        }
    }
}

struct Bank {
    desks: Vec<Desk>,
    active: usize,
    outgoing: usize,
    left: usize,
    room: Room,
    tilt: [Biquad; 2],
    gain: f32,
}
impl Bank {
    fn new() -> Self {
        let mut desks: Vec<_> = MODELS
            .into_iter()
            .map(|m| Desk::new(m, Art::Arco))
            .collect();
        // Non-Arco bass has a different bridge, modal bank and radiation.
        desks.push(Desk::new(Kind::Bass, Art::Pizz));
        Self {
            desks,
            active: 0,
            outgoing: 0,
            left: 0,
            room: Room::new(),
            tilt: std::array::from_fn(|_| Biquad::new(Filter::HighShelf(0.), 1400., 0.7)),
            gain: 1.,
        }
    }
    fn select(&mut self, index: usize) {
        if index == self.active {
            return;
        }
        self.outgoing = self.active;
        self.left = FADE;
        self.active = index;
        self.desks[index].reset();
        self.room.reset();
    }
    fn tick(&mut self, patch: &Patch) -> [f32; 2] {
        let mut frame = self.desks[self.active].tick();
        if self.left != 0 {
            let old = self.desks[self.outgoing].tick();
            for c in 0..2 {
                frame[c] += old[c] * self.left as f32 / FADE as f32;
            }
            self.left -= 1;
        }
        // A pluck excites the bridge only once. Compensate on the output
        // side so the string excitation stays intact. Follow key switches
        // as well as presets, with the same smoothing as the volume knob.
        let player = &self.desks[self.active].players[0].player;
        let trim = match (player.p.art, player.m.kind) {
            (Art::Pizz, Kind::Cello) => 2.8,
            (Art::Pizz, Kind::Bass) => 1.7,
            _ => 1.0,
        };
        self.gain += (patch.volume * trim - self.gain) * 0.004;
        for (x, filter) in frame.iter_mut().zip(&mut self.tilt) {
            *x = filter.tick(*x) * self.gain;
        }
        self.room.tick(frame, patch.room)
    }
}

struct Processor {
    motion: crate::motion::Motion,
    rate: f32,
    bank: Option<Bank>,
    converter: Converter,
    patch: Patch,
    notes: [(u8, u8); 4],
    count: usize,
    switch: Option<Art>,
    tempo: f32,
    bend: f32,
    pressure: u8,
    pedal: bool,
    cc: Option<f32>,
    automated: bool,
    dirty: bool,
}
impl Processor {
    fn new() -> Self {
        let mut p = Self {
            motion: crate::motion::Motion::default(),
            rate: INITIAL_RATE,
            bank: None,
            converter: Converter::new(INITIAL_RATE),
            patch: Patch::default(),
            notes: [(0, 0); 4],
            count: 0,
            switch: None,
            tempo: 120.,
            bend: 0.,
            pressure: 0,
            pedal: false,
            cc: None,
            automated: false,
            dirty: true,
        };
        for (i, param) in SPEC.params().iter().enumerate() {
            p.set_param(i, param.default);
        }
        p
    }
    fn flush(&mut self) {
        if !self.dirty && self.count == 0 {
            return;
        }
        let Some(bank) = &mut self.bank else { return };
        let p = &self.patch;
        let current = &bank.desks[bank.active].players[0].player;
        let art = if self.count != 0 || current.m.kind != p.model {
            self.switch.unwrap_or(p.params.art)
        } else {
            current.p.art
        };
        let index = if p.model == Kind::Bass && !art.uses_arco_bass() {
            4
        } else {
            p.model as usize
        };
        if bank.active != index {
            self.motion.reset();
        }
        bank.select(index);
        let desk = &mut bank.desks[index];
        let joining = desk.seat(p.duo, p.width);
        for filter in &mut bank.tilt {
            filter.set(Filter::HighShelf(6. * p.tilt), 1400., 0.7);
        }
        for (i, voice) in desk.active_players().iter_mut().enumerate() {
            let t = voice.n as f64 / 48000.;
            let player = &mut voice.player;
            player.articulation(art);
            player.p = Params {
                art,
                seed: player.p.seed,
                ..p.params.clone()
            };
            if p.sync > 0 {
                player.p.trem_rate = self.tempo / 60. * if p.sync == 1 { 2. } else { 4. };
            }
            if i == 1 {
                Desk::shape_partner(&mut player.p);
            }
            player.cc = self.cc;
            player.controller(t, 64, if self.pedal { 127 } else { 0 });
            player.expression(self.pressure, self.bend * p.range);
            if self.count != 0 {
                player.chord(t, &self.notes[..self.count]);
            }
            voice.configure(p.strings, p.noise, p.mute, p.resonance, p.wolf);
        }
        if joining && self.count == 0 {
            desk.join_held_notes();
        }
        self.count = 0;
        self.dirty = false;
    }
}
impl Dsp for Processor {
    fn tap(&self) -> Option<std::sync::Arc<komponist_processor::SampleTap>> {
        Some(self.motion.tap.clone())
    }
    fn activate(&mut self, rate: f32) {
        self.rate = if SAMPLE_RATES.contains(&rate) {
            rate
        } else {
            INITIAL_RATE
        };
        self.converter = Converter::new(self.rate);
        if self.bank.is_none() {
            self.bank = Some(Bank::new());
        }
        self.reset();
    }
    fn latency(&self) -> u32 {
        self.converter.latency()
    }
    fn is_instrument(&self) -> bool {
        true
    }
    fn set_param(&mut self, index: usize, value: f64) {
        use Wire::*;
        let Some(wire) = device::wire(index) else {
            return;
        };
        let p = &mut self.patch;
        let f = value as f32;
        let on = f >= 0.5;
        let n = value as usize;
        match wire {
            Model => {
                p.model = MODELS[n];
                p.wolf = if p.model == Kind::Cello { 0.6 } else { 0.2 };
            }
            Volume => p.volume = 10f32.powf(f / 20.),
            Dynamics => {
                p.params.dynamics = f;
                if self.bank.is_some() {
                    self.cc = Some(f);
                    self.automated = true;
                }
            }
            AutoDynamics => {
                p.params.auto_dyn = on;
                if on {
                    self.cc = None;
                    self.automated = false;
                }
            }
            Tuning => p.params.a4 = f,
            Players => p.duo = on,
            Width => p.width = f,
            Articulation => {
                p.params.art = Art::SWITCHES[n];
                self.switch = None;
            }
            KeySwitches => {
                p.keys = on;
                if !on {
                    self.switch = None;
                }
            }
            StringAuto => p.params.forced = n.checked_sub(1),
            OpenStrings => p.params.open_strings = on,
            PortamentoThreshold => p.params.port_thresh = f as u8,
            PortamentoTime => p.params.port_time = f * 0.001,
            BendRange => p.range = f,
            Vibrato => p.params.vibrato = f,
            VibratoRate => p.params.vib_rate = f,
            VibratoOnset => p.params.vib_onset = f * 0.001,
            TremoloRate => p.params.trem_rate = f,
            TremoloSync => p.sync = n as u8,
            SpiccatoLength => p.params.spiccato = f * 0.001,
            Release => p.params.release = [Ending::Short, Ending::Natural, Ending::Long][n],
            Pressure => p.params.pressure = f,
            ContactPoint => p.params.contact = f,
            BowNoise => p.noise = f,
            Attack => p.params.attack = f,
            Strings => p.strings = [StringType::Gut, StringType::Synthetic, StringType::Steel][n],
            PluckPosition => p.params.pluck_position = f,
            Snap => p.params.snap = f,
            Mute => p.mute = on,
            Resonance => p.resonance = f,
            Wolf => p.wolf = f,
            Body => p.tilt = f,
            Perspective => p.room = f,
        }
        self.dirty = true;
    }
    fn set_tempo(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0. && self.tempo != bpm as f32 {
            self.tempo = bpm as f32;
            self.dirty = true;
        }
    }
    fn reset(&mut self) {
        self.motion.reset();
        self.switch = None;
        self.pressure = 0;
        self.bend = 0.;
        self.cc = None;
        self.automated = false;
        self.pedal = false;
        self.count = 0;
        self.dirty = true;
        self.converter.reset();
        if let Some(bank) = &mut self.bank {
            bank.left = 0;
            bank.desks[bank.active].reset();
            bank.room.reset();
            bank.gain = self.patch.volume;
            for f in &mut bank.tilt {
                f.reset();
            }
        }
    }
    fn note_on(&mut self, key: u8, vel: u8) {
        if vel == 0 {
            return self.note_off(key);
        }
        if Art::SWITCH_KEYS.contains(&key) {
            if self.patch.keys {
                self.switch = Some(Art::SWITCHES[(key - Art::SWITCH_KEYS.start) as usize]);
            }
            return;
        }
        let m = crate::instruments::model(self.patch.model);
        if !(m.lo..=m.hi).contains(&key) {
            return;
        }
        if let Some(pair) = self.notes[..self.count]
            .iter_mut()
            .find(|pair| pair.0 == key)
        {
            pair.1 = vel;
        } else if self.count < 4 {
            self.notes[self.count] = (key, vel);
            self.count += 1;
        }
    }
    fn note_off(&mut self, key: u8) {
        if !(Art::SWITCH_KEYS.end..=127).contains(&key) {
            return;
        }
        if let Some(i) = self.notes[..self.count]
            .iter()
            .position(|pair| pair.0 == key)
        {
            self.count -= 1;
            self.notes[i] = self.notes[self.count];
        }
        self.flush();
        if let Some(bank) = &mut self.bank {
            for voice in bank.desks[bank.active].active_players() {
                voice.player.release(voice.n as f64 / 48000., key);
            }
        }
    }
    fn all_notes_off(&mut self) {
        self.reset();
    }
    fn controller(&mut self, _channel: u8, cc: u8, value: u8) {
        match cc {
            1 | 11 if !self.automated => self.cc = Some(f32::from(value.min(127)) / 127.),
            64 => self.pedal = value >= 64,
            120 => return self.reset(),
            121 => {
                self.cc = None;
                self.automated = false;
                self.pedal = false;
                self.pressure = 0;
                self.bend = 0.;
            }
            123 => {
                self.count = 0;
                self.pedal = false;
                if let Some(bank) = &mut self.bank {
                    for voice in bank.desks[bank.active].active_players() {
                        voice.player.controller(voice.n as f64 / 48000., 123, 0);
                    }
                }
            }
            _ => return,
        }
        self.dirty = true;
    }
    fn pressure(&mut self, value: f32) {
        self.pressure = (value * 127.).round() as u8;
        self.dirty = true;
    }
    fn pitch_bend(&mut self, value: f32) {
        self.bend = value;
        self.dirty = true;
    }
    fn mod_wheel(&mut self, value: f32) {
        self.controller(0, 1, (value * 127.).round() as u8);
    }
    fn process(&mut self, _input: [&[f32]; 2], [l, r]: [&mut [f32]; 2]) {
        if l.is_empty() {
            return;
        }
        self.flush();
        self.automated = false;
        let Some(bank) = &mut self.bank else {
            l.fill(0.);
            r.fill(0.);
            return;
        };
        for (left, right) in l.iter_mut().zip(r) {
            [*left, *right] = self
                .converter
                .next(|| bank.tick(&self.patch))
                .map(|x| instrument_output(x, 2.0));
        }
        self.motion
            .publish(&bank.desks[bank.active].players[0], l.len(), self.rate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::assert_no_alloc;
    fn set(p: &mut Processor, id: &str, value: f64) {
        let index = SPEC
            .params()
            .iter()
            .position(|v| v.id.as_str() == id)
            .unwrap();
        p.set_param(index, value);
    }
    fn render<const N: usize>(p: &mut Processor) -> [f32; N] {
        let mut out = [0.; N];
        p.process([&[]; 2], [&mut out, &mut [0.; N]]);
        out
    }
    #[test]
    fn changes_of_seating_are_allocation_free_and_pick_up_held_notes() {
        let mut p = Processor::new();
        p.activate(48000.);
        let latency = p.latency();
        assert_no_alloc(|| {
            p.note_on(71, 96);
            render::<2048>(&mut p);
            for _ in 0..3 {
                set(&mut p, "players", 1.);
                let duo = render::<2048>(&mut p);
                assert!(duo.iter().all(|v| v.is_finite()));
                let partner = &p.bank.as_ref().unwrap().desks[0].players[1];
                let mut pose = [0.; 16];
                partner.player.pose(partner.n as f64 / 48000., &mut pose);
                assert!(pose[4..8].iter().any(|&v| v > 0.));
                set(&mut p, "players", 0.);
                render::<512>(&mut p);
                let stopped = p.bank.as_ref().unwrap().desks[0].players[1].n;
                render::<512>(&mut p);
                assert_eq!(p.bank.as_ref().unwrap().desks[0].players[1].n, stopped);
            }
            p.note_off(71);
            set(&mut p, "players", 1.);
            p.reset();
            assert_eq!(render::<1024>(&mut p), [0.; 1024]);
        });
        assert_eq!(p.latency(), latency);
    }

    #[test]
    fn switching_instruments_drops_the_previous_bridge_levels() {
        let mut p = Processor::new();
        p.activate(48000.);
        let tap = p.tap().unwrap();
        tap.want_frames(16384);
        p.note_on(71, 98);
        render::<4096>(&mut p);
        p.note_off(71);
        let mut before = [0.; 16];
        tap.read_latest(&mut before).unwrap();
        assert!(before[4..8].iter().any(|v| *v > 0.));
        set(&mut p, "model", 2.);
        assert_no_alloc(|| {
            render::<256>(&mut p);
        });
        let mut frame = [0.; 16];
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(frame, [0.; 16]);
    }

    #[test]
    fn the_live_tap_distinguishes_stops_harmonics_and_plucks_without_allocating() {
        let mut p = Processor::new();
        p.activate(48000.);
        let tap = p.tap().unwrap();
        let mut frame = [0.; 16];
        tap.want_frames(1 << 20);
        for (art, key) in [(0., 71), (3., 71), (5., 81), (6., 71)] {
            p.reset();
            set(&mut p, "articulation", art);
            set(&mut p, "string_auto", 3.);
            assert_no_alloc(|| {
                p.note_on(key, 98);
                render::<4096>(&mut p);
            });
            tap.read_latest(&mut frame).unwrap();
            assert!(frame.iter().all(|v| v.is_finite()));
            assert!(frame[6] > 0., "{frame:?}");
            assert_eq!(frame[13], art as f32 + 1.);
            assert_eq!(frame[2] < 0., art == 5.);
            assert_eq!(frame[12] == 0., art == 3.);
            p.note_off(key);
            render::<4096>(&mut p);
            tap.read_latest(&mut frame).unwrap();
            assert!(frame[6] <= 0.);
        }
        p.reset();
        render::<256>(&mut p);
        tap.read_latest(&mut frame).unwrap();
        assert_eq!(frame, [0.; 16]);
    }
    #[test]
    fn endless_switch_sustains_the_arco_bass_duo_without_allocating() {
        let mut p = Processor::new();
        p.activate(48000.);
        set(&mut p, "model", 3.);
        set(&mut p, "players", 1.);
        set(&mut p, "key_switches", 1.);
        assert_no_alloc(|| {
            p.note_on(18, 100);
            p.note_off(18);
            p.note_on(38, 94);
            for _ in 0..60 {
                let audio = render::<4800>(&mut p);
                assert!(audio.iter().all(|x| x.is_finite()));
                assert!(audio.iter().any(|x| x.abs() > 1e-6));
            }
            let bank = p.bank.as_ref().unwrap();
            assert_eq!(bank.active, Kind::Bass as usize);
            for voice in &bank.desks[bank.active].players {
                assert_eq!(voice.player.p.art, Art::Endless);
                assert!(voice.player.ctl.iter().any(|s| s.b > 0.));
            }
            p.note_off(38);
            for _ in 0..4 {
                render::<4800>(&mut p);
            }
            let bank = p.bank.as_ref().unwrap();
            for voice in &bank.desks[bank.active].players {
                assert!(voice.player.ctl.iter().all(|s| s.b == 0.));
            }
        });
    }

    #[test]
    fn silent_switches_apply_at_the_next_attack_and_model_tails_last_twenty_ms() {
        let mut p = Processor::new();
        p.activate(48000.);
        assert_no_alloc(|| {
            p.note_on(15, 100);
            assert!(p.switch.is_none());
            set(&mut p, "key_switches", 1.);
            for key in 12..=18 {
                p.note_on(key, 100);
                p.note_off(key);
                assert_eq!(render::<256>(&mut p), [0.; 256]);
            }
            p.note_on(68, 88);
            p.note_on(15, 80);
            p.note_off(15);
            render::<4096>(&mut p);
            p.note_on(12, 100);
            render::<64>(&mut p);
            assert_eq!(
                p.bank.as_ref().unwrap().desks[0].players[0].player.p.art,
                Art::Pizz
            );
            set(&mut p, "model", 1.);
            set(&mut p, "model", 3.);
            let tail = render::<960>(&mut p);
            assert!(tail.iter().any(|x| x.abs() > 1e-6));
            let bank = p.bank.as_ref().unwrap();
            assert_eq!(bank.active, 3);
            assert_eq!(bank.left, 0);
            p.note_on(38, 99);
            render::<512>(&mut p);
            p.note_on(15, 100);
            p.note_on(40, 100);
            render::<64>(&mut p);
            assert_eq!(p.bank.as_ref().unwrap().active, 4);
            p.controller(0, 120, 0);
            assert_eq!(render::<256>(&mut p), [0.; 256]);
            assert_eq!(p.switch, None);
        });
    }
    #[test]
    fn controller_and_automation_priority_is_sample_local() {
        let mut p = Processor::new();
        p.activate(48000.);
        set(&mut p, "dynamics", 0.7);
        p.controller(0, 11, 45);
        render::<1>(&mut p);
        assert_eq!(p.cc, Some(0.7));
        p.controller(0, 1, 127);
        assert_eq!(p.cc, Some(1.));
        p.controller(0, 121, 0);
        assert_eq!(p.cc, None);
    }
    #[test]
    fn host_rates_preserve_pitch_glides_and_reset_without_allocating() {
        let mut p = Processor::new();
        for rate in [8000., 44100., 48000., 96000., 384000.] {
            p.activate(rate);
            assert!(p.latency() > 0);
            assert_no_alloc(|| {
                p.note_on(69, 99);
                let mut peak = 0f32;
                for i in 0..32 {
                    p.pitch_bend(i as f32 / 16. - 1.);
                    for x in render::<256>(&mut p) {
                        assert!(x.is_finite());
                        peak = peak.max(x.abs());
                    }
                }
                assert!(peak > 1e-6);
                p.reset();
                assert_eq!(render::<256>(&mut p), [0.; 256]);
            });
        }
    }
}
