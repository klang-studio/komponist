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
    /// Wires whose value the device changed itself, as a consequence of another parameter (the
    /// effect swap of `fx{k}_pos`, the routing of `algorithm`, the derived `feedback` and
    /// `algorithm`), and that the host does not know yet. `process` reports them (#467).
    unreported: [bool; WIRE_COUNT],
}

impl Default for HexaPlugin {
    fn default() -> Self {
        let params = HexaParams::new(Parameters::from_infos(infos(Lang::En), choice));
        let snapshot = params.snapshot();
        Self {
            params: Arc::new(params),
            dsp: HexaProcessor::new(snapshot.patch),
            applied: snapshot.applied.map(Some),
            unreported: [false; WIRE_COUNT],
        }
    }
}

impl HexaPlugin {
    /// Applies the parameter values the host changed and marks the wires the device moved on its
    /// own as [`unreported`](Self::unreported).
    fn apply_parameters(&mut self) {
        if let Some(restored) = self.params.to_audio.pop() {
            self.dsp.replace_patch(restored.patch);
            self.applied = restored.applied.map(Some);
            self.unreported = [false; WIRE_COUNT];
        }

        let mut updates = [EMPTY_EVENT; WIRE_COUNT];
        let mut sent = [None; WIRE_COUNT];
        let mut count = 0;
        for (wire, value) in self.applied.iter_mut().enumerate() {
            if let Some(value) = self.params.bindings.changed_value(wire, value) {
                updates[count].kind = EventKind::Param {
                    id: wire as u32,
                    value,
                };
                sent[wire] = Some(value);
                count += 1;
            }
        }
        if count == 0 {
            return;
        }
        let before = *self.dsp.patch();
        // The derived controls lead the wire order. What they read back right after their own
        // write is what the host set (`algorithm` 5 may read back as the equal-routing 4); only
        // a later write of the same block that moves them again is the device's own change.
        let derived = updates[..count]
            .iter()
            .take_while(|update| wire_field(update).is_derived())
            .count();
        if derived != 0 {
            self.dsp
                .render_events(&updates[..derived], [&mut [], &mut []]);
            for update in &updates[..derived] {
                let field = wire_field(update);
                sent[field.wire() as usize] = Some(field.get(self.dsp.patch()));
            }
        }
        self.dsp
            .render_events(&updates[derived..count], [&mut [], &mut []]);

        let after = self.dsp.patch();
        for (wire, unreported) in self.unreported.iter_mut().enumerate() {
            let field = Field::from_wire(wire as u32).expect("valid Hexa wire ID");
            let value = field.get(after);
            match sent[wire] {
                Some(expected) => *unreported = !same_value(value, expected),
                None => *unreported |= value != field.get(&before),
            }
        }
        self.publish();
    }

    /// Reports the values of the [`unreported`](Self::unreported) wires to the host. Their
    /// bindings take the patch's value, so the next [`apply_parameters`](Self::apply_parameters)
    /// does not write it back. RT-safe.
    fn report_coupled(&mut self, context: &mut impl ProcessContext<Self>) {
        let mut reported = false;
        for (wire, unreported) in self.unreported.iter_mut().enumerate() {
            if !std::mem::take(unreported) {
                continue;
            }
            let field = Field::from_wire(wire as u32).expect("valid Hexa wire ID");
            let plain = field.get(self.dsp.patch());
            if let Some(raw) = self.params.bindings.report(wire, plain, context) {
                self.applied[wire] = Some(raw);
                reported = true;
            }
        }
        if reported {
            self.publish();
        }
    }

    /// Hands the patch and the binding values it follows to the state thread.
    fn publish(&self) {
        self.params.from_audio.force_push(Snapshot {
            patch: *self.dsp.patch(),
            applied: self
                .applied
                .map(|value| value.expect("initialized Hexa binding")),
        });
    }
}

/// The field of a parameter update.
fn wire_field(update: &Event) -> Field {
    match update.kind {
        EventKind::Param { id, .. } => Field::from_wire(id).expect("valid Hexa wire ID"),
        _ => unreachable!("parameter updates only"),
    }
}

/// Whether the device kept the value the host sent: the patch stores `f32`, so a continuous value
/// reads back rounded.
fn same_value(value: f64, sent: f64) -> bool {
    value == sent || (value - sent).abs() <= 1e-6 * value.abs().max(sent.abs())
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
        self.report_coupled(context);
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("expected stereo main output");
        };
        // The voice filters' output goes to the spectrum while the host asks for it and the
        // card's „Analyse“ is on, as the EQ does with its output.
        let Self { dsp, params, .. } = self;
        let mut tap = |l: &[f32], r: &[f32]| params.spectrum.record(l, r);
        let mut done = 0;
        while let Some(event) = context.next_event() {
            let at = (event.timing() as usize).clamp(done, left.len());
            if let Some(kind) = engine_event(event) {
                if at > done {
                    render(dsp, [&mut left[done..at], &mut right[done..at]], &mut tap);
                    done = at;
                }
                dsp.render_events(&[Event { offset: 0, kind }], [&mut [], &mut []]);
            }
        }
        render(dsp, [&mut left[done..], &mut right[done..]], &mut tap);
        ProcessStatus::KeepAlive
    }
}

/// Renders one span, tapping the voice filters' output while the patch's `analyse` is on.
fn render(dsp: &mut HexaProcessor, out: [&mut [f32]; 2], tap: &mut impl FnMut(&[f32], &[f32])) {
    if dsp.patch().filters[0].analyse {
        dsp.render_events_tapped(&[], out, tap);
    } else {
        dsp.render_events(&[], out);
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
        let spectrum = komponist_bundled_clap_adapter::spectrum::extension::<Self, HexaParams>(id);
        if !spectrum.is_null() {
            return spectrum;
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
