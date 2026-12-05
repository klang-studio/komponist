//! Pixel as a bundled CLAP instrument: the device's engine and parameters, with the drawn wave and
//! the step values as persisted fields of the CLAP state (`wave`, `seq`: the same JSON as the
//! device state's keys). Loading a state or a factory preset hands the data to the engine through
//! its [`DataHandle`], without locks or allocation on the audio thread; sounding voices go on.

use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::sync::Arc;

use komponist_bundled_clap_adapter::presets::{
    FactoryPreset, FactoryPresets, embedded_load_extension,
};
use komponist_bundled_clap_adapter::{
    Binding, DeviceDefinition, Parameters, device_labels, panel_from_parts, to_device_note,
};
use komponist_device_core::{Dsp, SAMPLE_RATES, Spec, dispatch_note, pinned_clap_state};
use komponist_i18n::Lang;
use komponist_model::params::layout::{CellParam, GraphConfig};
use komponist_model::params::{ParamId, ParamInfo};
use komponist_native_clap_sdk::{DeviceData, GraphLabels, Labels, NativeClapLayout, Panel};
use komponist_pixel::data::{SEQ_KEY, WAVE_KEY};
use komponist_pixel::presets::{LIST, preset_data};
use komponist_pixel::{Data, DataHandle, Pixel};
use nice_plug::prelude::*;

const STEREO: NonZeroU32 = NonZeroU32::new(2).unwrap();

macro_rules! stable_choice {
    ($name:ident { $($variant:ident => $id:literal, $text:literal);+ $(;)? }) => {
        #[derive(Clone, Copy, Enum, PartialEq)]
        enum $name {
            $(#[id = $id] #[name = $text] $variant),+
        }
    };
}

stable_choice!(Shape {
    Pulse => "pulse", "Pulse";
    Triangle => "triangle", "Triangle";
    Custom => "custom", "Custom";
    Noise => "noise", "Noise";
});
stable_choice!(PulseWidth {
    Eighth => "12-5", "12.5%";
    Quarter => "25", "25%";
    Half => "50", "50%";
    ThreeQuarters => "75", "75%";
});
stable_choice!(NoiseMode {
    Long => "long", "Long";
    Short => "short", "Short";
});
stable_choice!(Chip {
    Clean => "clean", "Clean";
    Console => "console", "Console";
    Handheld => "handheld", "Handheld";
    Home => "home-computer", "Home Computer";
});
stable_choice!(SequenceDivision {
    Quarter => "1-4", "1/4";
    QuarterTriplet => "1-4t", "1/4T";
    Eighth => "1-8", "1/8";
    EighthTriplet => "1-8t", "1/8T";
    Sixteenth => "1-16", "1/16";
    SixteenthTriplet => "1-16t", "1/16T";
    ThirtySecond => "1-32", "1/32";
    ThirtySecondTriplet => "1-32t", "1/32T";
    SixtyFourth => "1-64", "1/64";
    SixtyFourthTriplet => "1-64t", "1/64T";
});
stable_choice!(ArpMode {
    Offset => "offset", "Offset";
    Fixed => "fixed", "Fixed";
});
stable_choice!(SumMode {
    Offset => "offset", "Offset";
    Cumulative => "cumulative", "Cumulative";
});
stable_choice!(VoiceMode {
    Poly => "poly", "Poly";
    Mono => "mono", "Mono";
    ChipArp => "chip-arp", "Chip Arp";
});
stable_choice!(Order {
    Up => "up", "Up";
    Down => "down", "Down";
    Played => "as-played", "As Played";
});
stable_choice!(ArpDivision {
    Eighth => "1-8", "1/8";
    EighthTriplet => "1-8t", "1/8T";
    Sixteenth => "1-16", "1/16";
    SixteenthTriplet => "1-16t", "1/16T";
    ThirtySecond => "1-32", "1/32";
    ThirtySecondTriplet => "1-32t", "1/32T";
    SixtyFourth => "1-64", "1/64";
    SixtyFourthTriplet => "1-64t", "1/64T";
});
stable_choice!(VibratoShape {
    Sine => "sine", "Sine";
    Triangle => "triangle", "Triangle";
    Square => "square", "Square";
    Steps => "steps", "Steps";
});
stable_choice!(VibratoDivision {
    Whole => "1-1", "1/1";
    Half => "1-2", "1/2";
    Quarter => "1-4", "1/4";
    Eighth => "1-8", "1/8";
    Sixteenth => "1-16", "1/16";
    ThirtySecond => "1-32", "1/32";
});

/// The spec, the stable identity and the typed choices.
struct PixelDevice;

impl DeviceDefinition for PixelDevice {
    const SPEC: &'static Spec = &komponist_pixel::SPEC;
    const NAME: &'static str = komponist_pixel::NAME;
    const ID: &'static str = "org.klang-studio.komponist.pixel";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];

    fn choice(info: &'static ParamInfo) -> Option<Binding> {
        Some(match info.id.as_str() {
            "shape" => Binding::choice::<Shape>(info),
            "pulse_width" => Binding::choice::<PulseWidth>(info),
            "noise_mode" => Binding::choice::<NoiseMode>(info),
            "chip" => Binding::choice::<Chip>(info),
            "vol_div" | "arp_div" | "pitch_div" | "fine_div" | "shape_div" | "pw_div" => {
                Binding::choice::<SequenceDivision>(info)
            }
            "arp_mode" => Binding::choice::<ArpMode>(info),
            "pitch_mode" | "fine_mode" => Binding::choice::<SumMode>(info),
            "voice_mode" => Binding::choice::<VoiceMode>(info),
            "chip_arp_order" => Binding::choice::<Order>(info),
            "chip_arp_div" => Binding::choice::<ArpDivision>(info),
            "vib_shape" => Binding::choice::<VibratoShape>(info),
            "vib_div" => Binding::choice::<VibratoDivision>(info),
            _ => return None,
        })
    }
}

/// The persisted fields of `data`: the wave and the step values as JSON text.
fn data_fields(data: &Data) -> BTreeMap<String, String> {
    BTreeMap::from([
        (WAVE_KEY.into(), data.wave_json().to_string()),
        (SEQ_KEY.into(), data.seq_json().to_string()),
    ])
}

/// The data in persisted `fields`; a missing or unreadable field gives that part's default.
fn fields_data(fields: &BTreeMap<String, String>) -> Data {
    let parse = |key: &str| {
        fields
            .get(key)
            .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
    };
    Data::from_json(parse(WAVE_KEY).as_ref(), parse(SEQ_KEY).as_ref())
}

/// The parameters and the handle to the engine's data.
struct PixelParams {
    bindings: Parameters,
    handle: DataHandle,
}

// SAFETY: The bound parameters are owned by `bindings` for the lifetime of this Params object.
unsafe impl Params for PixelParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        self.bindings.param_map()
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        data_fields(&self.handle.data())
    }

    fn deserialize_fields(&self, fields: &BTreeMap<String, String>) {
        // A state holds all of the device: missing data means the defaults.
        self.handle.set_data(fields_data(fields));
    }
}

mod device_data;

/// The bundled Pixel instrument.
struct PixelPlugin {
    params: Arc<PixelParams>,
    dsp: Pixel,
    applied: Vec<Option<f64>>,
    silence: Vec<f32>,
}

impl Default for PixelPlugin {
    fn default() -> Self {
        let dsp = Pixel::new();
        let bindings = Parameters::new(PixelDevice::SPEC, PixelDevice::choice);
        Self {
            applied: bindings.unapplied_values(),
            params: Arc::new(PixelParams {
                bindings,
                handle: dsp.handle(),
            }),
            dsp,
            silence: Vec::new(),
        }
    }
}

impl PixelPlugin {
    fn apply_params(&mut self) {
        for (index, applied) in self.applied.iter_mut().enumerate() {
            if let Some(value) = self.params.bindings.changed_value(index, applied) {
                self.dsp.set_param(index, value);
            }
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let silence = &self.silence[..left.len()];
        self.dsp.process([silence, silence], [left, right]);
    }
}

impl Plugin for PixelPlugin {
    const NAME: &'static str = PixelDevice::NAME;
    const VENDOR: &'static str = "klang-studio";
    const URL: &'static str = "https://github.com/klang-studio/komponist";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = PixelDevice::VERSION;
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
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        if !SAMPLE_RATES.contains(&config.sample_rate) {
            return false;
        }
        self.silence.resize(config.max_buffer_size as usize, 0.0);
        self.apply_params();
        self.dsp.activate(config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.apply_params();
        self.dsp.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.apply_params();
        let transport = context.transport();
        let (tempo, beat) = (
            transport.tempo,
            transport.playing.then(|| transport.pos_beats()).flatten(),
        );
        if let Some(tempo) = tempo {
            self.dsp.set_tempo(tempo);
        }
        self.dsp.set_transport(beat);
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("expected stereo outputs");
        };
        let frames = left.len();
        let mut rendered = 0;
        while let Some(event) = context.next_event() {
            let at = (event.timing() as usize).clamp(rendered, frames);
            if at > rendered {
                self.render(&mut left[rendered..at], &mut right[rendered..at]);
                rendered = at;
            }
            if let Some(note) = to_device_note(event) {
                dispatch_note(&mut self.dsp, note);
            }
        }
        if rendered < frames {
            self.render(&mut left[rendered..], &mut right[rendered..]);
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for PixelPlugin {
    const CLAP_ID: &'static str = PixelDevice::ID;
    const CLAP_DESCRIPTION: Option<&'static str> = None;
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = PixelDevice::FEATURES;

    fn clap_custom_extension_data(&self) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        Some(self.params.clone())
    }

    unsafe fn clap_custom_extension(id: &CStr) -> *const c_void {
        let preset = embedded_load_extension::<Self>(id);
        if !preset.is_null() {
            return preset;
        }
        if id == komponist_native_clap_sdk::device_data::EXTENSION_ID {
            return komponist_native_clap_sdk::device_data::extension::<Self, PixelParams>(id);
        }
        if id == komponist_native_clap_sdk::signal_taps::EXTENSION_ID {
            return device_data::signal_taps();
        }
        komponist_native_clap_sdk::extension::<Self>(id)
    }
}

/// Labels in both languages from a catalog function.
fn labels_of(text: impl Fn(Lang) -> String) -> Labels {
    Lang::ALL
        .into_iter()
        .map(|lang| (lang.code().into(), text(lang)))
        .collect()
}

/// A graph's name and description in a language, and the parameters its title names.
type GraphTexts = (
    fn(Lang) -> String,
    fn(Lang) -> String,
    &'static [&'static str],
);

/// The names, descriptions and value titles of Pixel's graphs.
fn graph_labels(config: GraphConfig) -> GraphLabels {
    let (name, description, title_params): GraphTexts = match config {
        GraphConfig::SampleGrid => (
            |t| t.graph_title_pixel_wave().into(),
            |t| t.label_pixel_wave_description().into(),
            &["shape"],
        ),
        GraphConfig::Quantize => (
            |t| t.graph_title_pixel_chip().into(),
            |t| t.label_pixel_chip_description().into(),
            &["chip"],
        ),
        // The SDK puts the selected sequence's name in for `{selection}`.
        GraphConfig::Steps => (
            |t| t.graph_title_pixel_sequence("{selection}"),
            |t| t.label_pixel_sequence_description().into(),
            &[],
        ),
        GraphConfig::LfoShape => (
            |t| t.graph_title_pixel_vibrato().into(),
            |t| t.label_pixel_vibrato_description().into(),
            &["vib_shape"],
        ),
        _ => unreachable!("Pixel graph"),
    };
    GraphLabels {
        name: labels_of(name),
        description: labels_of(description),
        hide_title: false,
        signal_taps: if config == GraphConfig::Steps {
            [("playheads".into(), device_data::STEPS_TAP.into())].into()
        } else {
            Default::default()
        },
        asset_slot: None,
        waveform_markers: false,
        waveform_toolbar: false,
        waveform_slice_controls: None,
        audition_note: None,
        trim_unit: None,
        title_params: title_params.iter().map(|id| ParamId::new(*id)).collect(),
    }
}

/// The parameters a chip character sets when it is chosen (Pixel proposal §3.5, Q6): bits,
/// rate, low pass and smooth, as CLAP plain values.
fn chip_settings() -> Vec<Vec<(ParamId, f64)>> {
    let spec = PixelDevice::SPEC;
    let clap = |id: &str, plain: f64| {
        let info = spec
            .params()
            .iter()
            .find(|info| info.id.as_str() == id)
            .expect("a Pixel parameter");
        (
            ParamId::new(id),
            komponist_device_core::pinned_clap_state::to_clap(info, plain),
        )
    };
    komponist_pixel::params::CHIP_SETTINGS
        .iter()
        .map(|&(bits, rate, lowpass, smooth)| {
            vec![
                clap("bits", bits),
                clap("rate", rate),
                clap("lowpass", lowpass),
                clap("smooth", f64::from(u8::from(smooth))),
            ]
        })
        .collect()
}

impl NativeClapLayout for PixelPlugin {
    fn panel() -> Panel {
        let spec = PixelDevice::SPEC;
        let english = spec.layout_in(Lang::En);
        let german = spec.layout_in(Lang::De);
        let mut panel = panel_from_parts(
            |lang| spec.layout_in(lang).clone(),
            spec.params_in(Lang::En),
            spec.params_in(Lang::De),
        );
        let labels = |en: &str, de: &str| -> Labels {
            [("en".into(), en.into()), ("de".into(), de.into())].into()
        };
        let mut action_labels = BTreeMap::new();
        for (page_index, (en, de)) in english.pages.iter().zip(&german.pages).enumerate() {
            for (cell_index, (en, de)) in en.cells.iter().zip(&de.cells).enumerate() {
                match (&en.param, &de.param) {
                    // The sequence switch is a context selection: its name and entries come
                    // from the layout.
                    (
                        CellParam::Choice {
                            key,
                            label: en_label,
                            options: en_options,
                            ..
                        },
                        CellParam::Choice {
                            label: de_label,
                            options: de_options,
                            ..
                        },
                    ) => {
                        let key = ParamId::new(*key);
                        panel
                            .parameter_labels
                            .insert(key.clone(), labels(en_label, de_label));
                        panel.choice_labels.insert(
                            key,
                            en_options
                                .iter()
                                .zip(de_options)
                                .map(|((_, en), (_, de))| labels(en, de))
                                .collect(),
                        );
                    }
                    (
                        CellParam::Actions {
                            key,
                            label: en_label,
                            lists: en_lists,
                            ..
                        },
                        CellParam::Actions {
                            label: de_label,
                            lists: de_lists,
                            ..
                        },
                    ) => {
                        panel
                            .parameter_labels
                            .insert(ParamId::new(*key), labels(en_label, de_label));
                        for ((id, en), (_, de)) in
                            en_lists.iter().flatten().zip(de_lists.iter().flatten())
                        {
                            action_labels.insert(*id, labels(en, de));
                        }
                    }
                    (CellParam::Graph(graph), _) => {
                        panel
                            .graph_labels
                            .insert((page_index, cell_index), graph_labels(graph.config));
                    }
                    _ => {}
                }
            }
        }
        panel.device_data = DeviceData {
            arrays: device_data::arrays(),
            action_labels,
        };
        panel
            .parameter_alternates
            .extend(device_data::tempo_alternates());
        for (rate, div, sync) in [
            ("chip_arp_rate", "chip_arp_div", "chip_arp_sync"),
            ("vib_rate", "vib_div", "vib_sync"),
        ] {
            panel
                .parameter_alternates
                .insert(ParamId::new(rate), (ParamId::new(div), ParamId::new(sync)));
        }
        panel
            .choice_settings
            .insert(ParamId::new("chip"), chip_settings());
        panel.device_labels = Some(device_labels(&spec.catalog));
        panel
    }
}

/// A parameter as the wrapper saves it: a typed choice by its stable id, so a fresh instance's
/// state equals „Init“'s and the start report finds it; everything else as the adapter encodes it.
fn saved_parameter(info: &'static ParamInfo, value: f64) -> serde_json::Value {
    let id = PixelDevice::choice(info)
        .and_then(|binding| binding.choice_of())
        .and_then(|choice| choice.ids?.get(value.round().max(0.0) as usize).copied());
    match id {
        Some(id) => serde_json::json!({ "string": id }),
        None => pinned_clap_state::parameter(info, value).0,
    }
}

impl FactoryPresets for PixelPlugin {
    fn metadata() -> impl Iterator<Item = FactoryPreset> {
        LIST.iter().map(|preset| FactoryPreset {
            name: preset.name,
            key: preset.name.into(),
            category: Some(preset.category),
        })
    }

    fn state(key: &str) -> Option<Vec<u8>> {
        let spec = PixelDevice::SPEC;
        let index = spec
            .presets()
            .iter()
            .position(|preset| preset.name == key)?;
        let values = spec.preset_values(index)?;
        let params = spec
            .params()
            .iter()
            .zip(values)
            .map(|(info, value)| (info.id.as_str().into(), saved_parameter(info, value)))
            .collect();
        let fields = data_fields(&preset_data(index)?)
            .into_iter()
            .map(|(key, text)| (key, serde_json::Value::String(text)))
            .collect();
        Some(pinned_clap_state::encode(Self::VERSION, params, fields))
    }
}

komponist_bundled_clap_adapter::export_with_presets!(PixelPlugin, PixelPlugin);

#[cfg(test)]
mod tests;

/// The shared CLAP test host of the bundled devices (#231); the tests use only its `Instance`.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../layout_contract.rs"]
mod layout_contract;

#[cfg(test)]
#[test]
fn choice_bindings_match_the_model() {
    komponist_bundled_clap_adapter::assert_choice_bindings::<PixelDevice>();
}
