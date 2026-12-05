//! Hexa CLAP instrument with native SDK bindings and complete preset patch state.

mod panel;
mod state;

use std::ffi::{CStr, c_void};
use std::sync::{Arc, OnceLock};

use komponist_bundled_clap_adapter::presets::{
    FactoryPreset, FactoryPresets, embedded_load_extension,
};
use komponist_bundled_clap_adapter::{Binding, Parameters};
use komponist_hexa::device::{
    self, Field, FilterField, FxField, Global, LfoField, OpField, OpParam, RouteField, WIRE_COUNT,
};
use komponist_hexa::{HexaProcessor, default_patch};
use komponist_i18n::Lang;
use komponist_model::params::{ParamInfo, ParamKind};
use komponist_native_clap_sdk::{NativeClapLayout, Panel};
use komponist_processor::{Event, EventKind, NOTE_ID_NONE, Processor};
use nice_plug::prelude::*;

use crate::state::{HexaParams, Snapshot};

const STEREO: NonZeroU32 = NonZeroU32::new(2).unwrap();
const EMPTY_EVENT: Event = Event {
    offset: 0,
    kind: EventKind::AllNotesOff,
};

fn infos(lang: Lang) -> &'static [ParamInfo] {
    static INFOS: [OnceLock<Vec<ParamInfo>>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    INFOS[lang as usize].get_or_init(|| {
        let patch = default_patch();
        (0..WIRE_COUNT)
            .map(|wire| {
                let field = Field::from_wire(wire as u32).expect("valid Hexa wire ID");
                let mut info = field.info_in(lang);
                info.default = info.snap(field.get(&patch));
                info
            })
            .collect()
    })
}

/// A typed choice for the CLAP wrapper: its variants are the English choice names of the
/// parameter `$key` (every parameter of the same table row shares them), its index the plain value.
macro_rules! hexa_choice {
    ($($name:ident = $key:literal,)*) => {$(
        #[derive(Clone, Copy, PartialEq)]
        struct $name(usize);

        impl Enum for $name {
            fn variants() -> &'static [&'static str] {
                static VARIANTS: OnceLock<Vec<&'static str>> = OnceLock::new();
                VARIANTS.get_or_init(|| choice_names($key))
            }

            fn ids() -> Option<&'static [&'static str]> {
                None
            }

            fn to_index(self) -> usize {
                self.0
            }

            fn from_index(index: usize) -> Self {
                Self(if index < Self::variants().len() { index } else { 0 })
            }
        }
    )*};
}

hexa_choice! {
    VoiceModeChoice = "voice_mode",
    PitchModeChoice = "op1_pitch_mode",
    WaveChoice = "op1_wave",
    OperatorTypeChoice = "op1_type",
    FmModeChoice = "op1_fm_mode",
    LfoShapeChoice = "lfo1_shape",
    TargetChoice = "mod1_dst",
    SourceChoice = "mod1_src",
    FilterTypeChoice = "filter_type",
    FilterSlopeChoice = "filter_slope",
    DistortionChoice = "dist_type",
    DelayModeChoice = "delay_mode",
}

/// The English choice names of the parameter `key`.
fn choice_names(key: &str) -> Vec<&'static str> {
    let info = infos(Lang::En)
        .iter()
        .find(|info| info.id.as_str() == key)
        .unwrap_or_else(|| panic!("Hexa has no parameter {key}"));
    match &info.kind {
        ParamKind::Enum(names) => names.iter().map(String::as_str).collect(),
        _ => panic!("{key} is not a choice"),
    }
}

/// The typed binding of a choice parameter; `None` for the others.
fn choice(info: &'static ParamInfo) -> Option<Binding> {
    if !matches!(info.kind, ParamKind::Enum(_)) {
        return None;
    }
    let field = device::param(&info.id)?.field;
    Some(match field {
        Field::Global(Global::VoiceMode) => Binding::choice::<VoiceModeChoice>(info),
        Field::Op(_, OpField::Param(OpParam::PitchMode)) => {
            Binding::choice::<PitchModeChoice>(info)
        }
        Field::Op(_, OpField::Param(OpParam::Wave)) => Binding::choice::<WaveChoice>(info),
        Field::Op(_, OpField::Param(OpParam::Type)) => Binding::choice::<OperatorTypeChoice>(info),
        Field::Op(_, OpField::Param(OpParam::FmMode)) => Binding::choice::<FmModeChoice>(info),
        Field::Lfo(_, LfoField::Shape) => Binding::choice::<LfoShapeChoice>(info),
        Field::Route(_, RouteField::Dst) => Binding::choice::<TargetChoice>(info),
        Field::Route(_, RouteField::Src | RouteField::Via) => Binding::choice::<SourceChoice>(info),
        Field::Filter(FilterField::Type) => Binding::choice::<FilterTypeChoice>(info),
        Field::Filter(FilterField::Slope) => Binding::choice::<FilterSlopeChoice>(info),
        Field::Fx(FxField::DistType) => Binding::choice::<DistortionChoice>(info),
        Field::Fx(FxField::DelayMode) => Binding::choice::<DelayModeChoice>(info),
        _ => panic!("{} has no typed choice", info.id),
    })
}

struct HexaPlugin {
    params: Arc<HexaParams>,
    dsp: HexaProcessor,
    applied: [Option<f64>; WIRE_COUNT],
}

impl Default for HexaPlugin {
    fn default() -> Self {
        let params = HexaParams::new(Parameters::from_infos(infos(Lang::En), choice));
        let snapshot = params.snapshot();
        Self {
            params: Arc::new(params),
            dsp: HexaProcessor::new(snapshot.patch),
            applied: snapshot.applied.map(Some),
        }
    }
}

impl HexaPlugin {
    fn apply_parameters(&mut self) {
        if let Some(restored) = self.params.to_audio.pop() {
            self.dsp.replace_patch(restored.patch);
            self.applied = restored.applied.map(Some);
        }

        let mut updates = [EMPTY_EVENT; WIRE_COUNT];
        let mut sent = [false; WIRE_COUNT];
        let mut count = 0;
        for (wire, value) in self.applied.iter_mut().enumerate() {
            if let Some(value) = self.params.bindings.changed_value(wire, value) {
                updates[count].kind = EventKind::Param {
                    id: wire as u32,
                    value,
                };
                sent[wire] = true;
                count += 1;
            }
        }
        if count != 0 {
            let before = *self.dsp.patch();
            self.dsp
                .render_events(&updates[..count], [&mut [], &mut []]);
            // Coupled parameters (an effect position swap, the algorithm and the operators'
            // routing, the derived feedback): bindings that a change moved show the new value.
            let after = *self.dsp.patch();
            for (wire, applied) in self.applied.iter_mut().enumerate() {
                let Some(field) = Field::from_wire(wire as u32) else {
                    continue;
                };
                let value = field.get(&after);
                if !sent[wire] && value != field.get(&before) {
                    *applied = Some(self.params.bindings.store_plain(wire, value));
                }
            }
            self.params.from_audio.force_push(Snapshot {
                patch: *self.dsp.patch(),
                applied: self
                    .applied
                    .map(|value| value.expect("initialized Hexa binding")),
            });
        }
    }
}

impl Plugin for HexaPlugin {
    const NAME: &'static str = "Hexa";
    const VENDOR: &'static str = "klang-studio";
    const URL: &'static str = "https://github.com/klang-studio/komponist";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_output_channels: Some(STEREO),
        ..AudioIOLayout::const_default()
    }];

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.apply_parameters();
        if self
            .dsp
            .activate(config.sample_rate, config.max_buffer_size as usize)
            .is_err()
        {
            return false;
        }
        context.set_latency_samples(self.dsp.latency());
        true
    }

    fn reset(&mut self) {
        self.apply_parameters();
        self.dsp.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _auxiliary: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.apply_parameters();
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("expected stereo main output");
        };
        let mut done = 0;
        while let Some(event) = context.next_event() {
            let at = (event.timing() as usize).clamp(done, left.len());
            if let Some(kind) = engine_event(event) {
                if at > done {
                    self.dsp
                        .render_events(&[], [&mut left[done..at], &mut right[done..at]]);
                    done = at;
                }
                self.dsp
                    .render_events(&[Event { offset: 0, kind }], [&mut [], &mut []]);
            }
        }
        self.dsp
            .render_events(&[], [&mut left[done..], &mut right[done..]]);
        ProcessStatus::KeepAlive
    }
}

fn engine_event(event: NoteEvent<()>) -> Option<EventKind> {
    Some(match event {
        NoteEvent::NoteOn {
            key,
            velocity,
            channel,
            voice_id,
            ..
        } => EventKind::NoteOn {
            key: key.number()?,
            velocity: (velocity.clamp(0.0, 1.0) * 127.0).round().max(1.0) as u8,
            channel: channel.number().unwrap_or(0),
            note_id: voice_id.id().map_or(NOTE_ID_NONE, |id| id as u32),
        },
        NoteEvent::NoteOff {
            key,
            channel,
            voice_id,
            ..
        }
        | NoteEvent::Choke {
            key,
            channel,
            voice_id,
            ..
        } => {
            if let Some(key) = key.number() {
                EventKind::NoteOff {
                    key,
                    channel: channel.number().unwrap_or(0),
                    note_id: voice_id.id().map_or(NOTE_ID_NONE, |id| id as u32),
                }
            } else {
                EventKind::AllNotesOff
            }
        }
        NoteEvent::MidiCC {
            channel, cc, value, ..
        } => EventKind::Midi([0xb0 | channel, cc, (value * 127.0).round() as u8]),
        NoteEvent::MidiPitchBend { channel, value, .. } => {
            let value = (value * 16383.0).round() as u16;
            EventKind::Midi([0xe0 | channel, (value & 127) as u8, (value >> 7) as u8])
        }
        NoteEvent::MidiChannelPressure {
            channel, pressure, ..
        } => EventKind::Midi([0xd0 | channel, (pressure * 127.0).round() as u8, 0]),
        _ => return None,
    })
}

impl ClapPlugin for HexaPlugin {
    const CLAP_ID: &'static str = "org.klang-studio.komponist.hexa";
    const CLAP_DESCRIPTION: Option<&'static str> = None;
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];

    fn clap_custom_extension_data(&self) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        Some(self.params.clone())
    }

    unsafe fn clap_custom_extension(id: &CStr) -> *const c_void {
        let preset = embedded_load_extension::<Self>(id);
        if !preset.is_null() {
            return preset;
        }
        let display = komponist_native_clap_sdk::display::extension::<Self, HexaParams>(id);
        if !display.is_null() {
            return display;
        }
        komponist_native_clap_sdk::extension::<Self>(id)
    }
}

impl NativeClapLayout for HexaPlugin {
    fn panel() -> Panel {
        panel::panel()
    }
}

impl FactoryPresets for HexaPlugin {
    fn metadata() -> impl Iterator<Item = FactoryPreset> {
        komponist_hexa::presets().map(|preset| FactoryPreset {
            name: preset.name,
            key: preset.index.to_string().into(),
            category: Some(preset.category),
        })
    }

    fn state(key: &str) -> Option<Vec<u8>> {
        let index = key.parse::<usize>().ok()?;
        let patch = komponist_hexa::preset_patch(index)?;
        Some(komponist_hexa::state::encode_clap_patch(
            patch,
            Self::VERSION,
        ))
    }
}

komponist_bundled_clap_adapter::export_with_presets!(HexaPlugin, HexaPlugin);

#[cfg(test)]
mod tests;

/// The shared CLAP test host of the bundled devices (#231); the tests use only its `Instance`.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;
