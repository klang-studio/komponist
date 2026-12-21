//! Spec instrument adapter using the same DSP and ordered event slices as the engine.

use std::ffi::{CStr, c_void};
use std::marker::PhantomData;
use std::sync::Arc;

use komponist_device_core::{DeviceNote, Dsp, SAMPLE_RATES, dispatch_note, pitch_bend_bytes};
use komponist_device_sdk::{NativeClapLayout, Panel};
use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::*;

use crate::{AudioDefinition, STEREO, audio_panel_for, parameter};

/// What an instrument's CLAP extensions read from the instance: its signal taps and, for a
/// device that draws a canvas, its parameters.
pub(crate) struct InstrumentData<T> {
    meter: Option<crate::meter::Meter>,
    params: Arc<parameter::Parameters>,
    definition: PhantomData<fn() -> T>,
}

impl<T: AudioDefinition> crate::meter::MeterSource for InstrumentData<T> {
    fn meter(&self) -> Option<&crate::meter::Meter> {
        self.meter.as_ref()
    }
}

impl<T: AudioDefinition> komponist_device_sdk::display::DisplaySource for InstrumentData<T> {
    fn revision(&self) -> u64 {
        self.params.revision()
    }

    fn paint(&self, display: &mut komponist_device_sdk::display::Display) {
        if let Some(paint) = T::DISPLAY {
            paint(&self.params, display);
        }
    }
}

/// A stereo instrument backed by an existing spec DSP.
pub struct Instrument<T> {
    params: Arc<parameter::Parameters>,
    dsp: Box<dyn Dsp>,
    data: Arc<InstrumentData<T>>,
    applied: Vec<Option<f64>>,
    silence: Vec<f32>,
    // Volt retriggers voices by key. Track the corresponding CLAP address for each key.
    notes: [Option<(Channel, VoiceID)>; 128],
    definition: PhantomData<T>,
}

impl<T: AudioDefinition> Default for Instrument<T> {
    fn default() -> Self {
        let params = Arc::new(parameter::Parameters::new(T::SPEC, T::choice));
        let dsp = T::dsp();
        let meter = (!T::SIGNAL_TAPS.is_empty()).then(|| crate::meter::Meter::new(dsp.tap()));
        Self {
            data: Arc::new(InstrumentData {
                meter,
                params: Arc::clone(&params),
                definition: PhantomData,
            }),
            applied: vec![None; params.len()],
            params,
            dsp,
            silence: Vec::new(),
            notes: [None; 128],
            definition: PhantomData,
        }
    }
}

impl<T: AudioDefinition> Instrument<T> {
    fn apply_params(&mut self) {
        for (index, applied) in self.applied.iter_mut().enumerate() {
            if let Some(value) = self.params.changed_value(index, applied) {
                self.dsp.set_param(index, value);
            }
        }
    }
}

impl<T: AudioDefinition> Plugin for Instrument<T> {
    const NAME: &'static str = T::NAME;
    const VENDOR: &'static str = "klang-studio";
    const URL: &'static str = "https://github.com/klang-studio/komponist";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = T::VERSION;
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
        if !SAMPLE_RATES.contains(&config.sample_rate) {
            return false;
        }
        self.silence.resize(config.max_buffer_size as usize, 0.0);
        self.apply_params();
        self.dsp.activate(config.sample_rate);
        context.set_latency_samples(self.dsp.latency());
        true
    }

    fn reset(&mut self) {
        self.apply_params();
        self.notes.fill(None);
        self.dsp.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.apply_params();
        if let Some(tempo) = context.transport().tempo {
            self.dsp.set_tempo(tempo);
        }
        let transport = context.transport();
        self.dsp.set_transport(
            transport
                .pos_beats()
                .filter(|b| transport.playing && b.is_finite()),
        );
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("expected stereo main outputs");
        };
        let silence = &self.silence[..left.len()];
        let mut done = 0;
        while let Some(event) = context.next_event() {
            let at = (event.timing() as usize).clamp(done, left.len());
            if at > done {
                self.dsp.process(
                    [&silence[done..at]; 2],
                    [&mut left[done..at], &mut right[done..at]],
                );
                done = at;
            }
            if T::ADDRESSED_NOTES {
                if let Some(note) = to_device_note(event) {
                    dispatch_note(&mut *self.dsp, note);
                }
            } else {
                apply_note(&mut *self.dsp, &mut self.notes, event);
            }
        }
        if done < left.len() {
            self.dsp.process(
                [&silence[done..]; 2],
                [&mut left[done..], &mut right[done..]],
            );
        }
        ProcessStatus::KeepAlive
    }
}

pub(crate) fn apply_note(
    dsp: &mut dyn Dsp,
    notes: &mut [Option<(Channel, VoiceID)>; 128],
    event: NoteEvent<()>,
) {
    match event {
        NoteEvent::NoteOn {
            channel,
            key,
            voice_id,
            ..
        } => {
            if let Some(key) = key.number().filter(|key| *key < 128) {
                notes[usize::from(key)] = Some((channel, voice_id));
                if let Some(note) = to_device_note(event) {
                    dispatch_note(dsp, note);
                }
            }
        }
        NoteEvent::Choke {
            channel: Channel::Wildcard,
            key: Key::Wildcard,
            voice_id: VoiceID::Wildcard,
            ..
        } => {
            notes.fill(None);
            dispatch_note(dsp, DeviceNote::AllNotesOff);
        }
        NoteEvent::NoteOff {
            channel,
            key,
            voice_id,
            ..
        }
        | NoteEvent::Choke {
            channel,
            key,
            voice_id,
            ..
        } => {
            let choke = matches!(event, NoteEvent::Choke { .. });
            let mut release = |key, address: &mut Option<(Channel, VoiceID)>| {
                if address.is_some_and(|(note_ch, note_id)| {
                    (channel.is_wildcard() || channel == note_ch)
                        && (voice_id.is_wildcard() || voice_id == note_id)
                }) {
                    let note_id = voice_id.id().map(|id| id as u32);
                    if choke {
                        dispatch_note(
                            dsp,
                            DeviceNote::Choke {
                                key: Some(key),
                                note_id,
                                channel: channel.number(),
                            },
                        );
                        *address = None;
                    } else {
                        // Keep the address during release so a subsequent choke can still target it.
                        dispatch_note(
                            dsp,
                            DeviceNote::Off {
                                key,
                                note_id,
                                channel: channel.number(),
                            },
                        );
                    }
                }
            };
            if let Some(key) = key.number() {
                if let Some(address) = notes.get_mut(usize::from(key)) {
                    release(key, address);
                }
            } else {
                for (key, address) in notes.iter_mut().enumerate() {
                    release(key as u8, address);
                }
            }
        }
        NoteEvent::MidiCC { cc: 120 | 123, .. } => {
            // The key table follows the device: all notes end, whatever the channel.
            notes.fill(None);
            if let Some(note) = to_device_note(event) {
                dispatch_note(dsp, note);
            }
        }
        _ => {
            if let Some(note) = to_device_note(event) {
                dispatch_note(dsp, note);
            }
        }
    }
}

/// Translates a CLAP note or MIDI event to the host-independent [`DeviceNote`]; `None` for events
/// a device ignores. Wildcards stay wildcards: one definition for every bundled device (#223).
pub fn to_device_note(event: NoteEvent<()>) -> Option<DeviceNote> {
    let midi_value = |value: f32| (value.clamp(0.0, 1.0) * 127.0).round() as u8;
    Some(match event {
        NoteEvent::NoteOn {
            channel,
            key,
            voice_id,
            velocity,
            ..
        } => DeviceNote::On {
            key: key.number().filter(|key| *key < 128)?,
            velocity: (velocity.clamp(0.0, 1.0) * 127.0).round().max(1.0) as u8,
            note_id: voice_id.id().map(|id| id as u32),
            channel: channel.number(),
        },
        NoteEvent::NoteOff {
            channel,
            key,
            voice_id,
            ..
        } => DeviceNote::ReleaseGates {
            key: key.number(),
            note_id: voice_id.id().map(|id| id as u32),
            channel: channel.number(),
        },
        NoteEvent::MidiNoteOff { key, channel, .. } => DeviceNote::Off {
            key,
            note_id: None,
            channel: Some(channel),
        },
        // A choke stays a choke, a fully wildcard one too: a device that has its own choke cuts
        // every voice, the default turns it into all notes off (`Dsp::choke_note`).
        NoteEvent::Choke {
            channel,
            key,
            voice_id,
            ..
        } => DeviceNote::Choke {
            key: key.number(),
            note_id: voice_id.id().map(|id| id as u32),
            channel: channel.number(),
        },
        NoteEvent::MidiPitchBend { channel, value, .. } => DeviceNote::Midi(pitch_bend_bytes(
            channel,
            (value.clamp(0.0, 1.0) * 16383.0).round() as u16,
        )),
        NoteEvent::MidiCC {
            channel, cc, value, ..
        } => DeviceNote::Midi([0xB0 | (channel & 0x0F), cc & 0x7F, midi_value(value)]),
        NoteEvent::PolyPressure {
            channel,
            key,
            pressure,
            ..
        } => DeviceNote::Midi([
            0xA0 | (channel.number().unwrap_or(0) & 15),
            key.number()? & 127,
            midi_value(pressure),
        ]),
        NoteEvent::MidiChannelPressure {
            channel, pressure, ..
        } => DeviceNote::Midi([0xD0 | (channel & 0x0F), midi_value(pressure), 0]),
        _ => return None,
    })
}

use komponist_device_sdk::clap_abi::{
    ext::note_name::{clap_note_name, clap_plugin_note_name},
    plugin::clap_plugin,
    string_sizes::CLAP_NAME_SIZE,
};

use komponist_device_sdk::note_names::{self, NoteKind, NoteMetadata, Translation};

struct Names<T>(std::marker::PhantomData<T>);
impl<T: AudioDefinition> Names<T> {
    const METADATA: NoteMetadata = NoteMetadata {
        get: Self::metadata,
    };

    unsafe extern "C" fn metadata(_: *const c_void, index: u32, out: *mut Translation) -> u32 {
        let Some(note) = T::note_names().get(index as usize) else {
            return NoteKind::Note as u32;
        };
        if let Some(text) = note.german
            && !out.is_null()
            && text.len() < CLAP_NAME_SIZE
        {
            let mut bytes = [0; CLAP_NAME_SIZE];
            bytes[..text.len()].copy_from_slice(text.as_bytes());
            // SAFETY: the extension caller provides writable translation storage.
            unsafe { out.write(bytes) };
        }
        note.kind as u32
    }

    const EXTENSION: clap_plugin_note_name = clap_plugin_note_name {
        count: Some(Self::count),
        get: Some(Self::get),
    };
    unsafe extern "C" fn count(_: *const clap_plugin) -> u32 {
        T::note_names().len() as u32
    }
    unsafe extern "C" fn get(_: *const clap_plugin, index: u32, out: *mut clap_note_name) -> bool {
        let Some(note) = T::note_names().get(index as usize) else {
            return false;
        };
        let (key, label) = (note.key, note.name);
        if out.is_null() || key > 127 || label.len() >= CLAP_NAME_SIZE {
            return false;
        }
        let mut name = [0; CLAP_NAME_SIZE];
        for (dest, byte) in name.iter_mut().zip(label.bytes()) {
            *dest = byte as _;
        }
        // SAFETY: CLAP supplies writable storage for one note name on get.
        unsafe {
            out.write(clap_note_name {
                name,
                key: key.into(),
                channel: -1,
                port: 0,
            });
        }
        true
    }
}

impl<T: AudioDefinition> ClapPlugin for Instrument<T> {
    const CLAP_ID: &'static str = T::ID;
    const CLAP_DESCRIPTION: Option<&'static str> = None;
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = T::FEATURES;

    fn clap_custom_extension_data(&self) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        Some(self.data.clone() as Arc<_>)
    }
    unsafe fn clap_custom_extension(id: &CStr) -> *const c_void {
        if id == note_names::EXTENSION_ID && !T::note_names().is_empty() {
            return std::ptr::from_ref(&Names::<T>::METADATA).cast();
        }
        if id == komponist_device_sdk::clap_abi::ext::note_name::CLAP_EXT_NOTE_NAME
            && !T::note_names().is_empty()
        {
            return std::ptr::from_ref(&Names::<T>::EXTENSION).cast();
        }
        let taps = crate::meter::instrument_extension::<T>(id);
        if !taps.is_null() {
            return taps;
        }
        if id == komponist_device_sdk::display::EXTENSION_ID && T::DISPLAY.is_some() {
            return komponist_device_sdk::display::extension::<Self, InstrumentData<T>>(id);
        }
        let preset = crate::presets::load_extension::<T>(id);
        if !preset.is_null() {
            return preset;
        }
        komponist_device_sdk::extension::<Self>(id)
    }
}

impl<T: AudioDefinition> NativeClapLayout for Instrument<T> {
    fn panel() -> Panel {
        audio_panel_for::<T>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct NoteProbe(Vec<(u8, bool)>);

    impl Dsp for NoteProbe {
        fn activate(&mut self, _: f32) {}
        fn set_param(&mut self, _: usize, _: f64) {}
        fn process(&mut self, _: [&[f32]; 2], _: [&mut [f32]; 2]) {}
        fn reset(&mut self) {}
        fn note_off(&mut self, key: u8) {
            self.0.push((key, false));
        }
        fn choke_note(&mut self, key: Option<u8>, _: Option<u32>, _: Option<u8>) {
            self.0.push((key.unwrap(), true));
        }
        fn all_notes_off(&mut self) {
            // 255 stands for the global release.
            self.0.push((255, false));
        }
    }

    #[test]
    fn channel_mode_messages_end_all_notes_and_forget_the_keys() {
        for cc in [120, 123] {
            let mut dsp = NoteProbe::default();
            let mut held = [None; 128];
            for (channel, key) in [(2, 60), (3, 67)] {
                apply_note(
                    &mut dsp,
                    &mut held,
                    NoteEvent::NoteOn {
                        timing: 0,
                        channel: Channel::Number(channel),
                        key: Key::Number(key),
                        voice_id: VoiceID::ID(i32::from(key)),
                        velocity: 1.0,
                    },
                );
            }
            apply_note(
                &mut dsp,
                &mut held,
                NoteEvent::MidiCC {
                    timing: 5,
                    channel: 2,
                    cc,
                    value: 0.0,
                },
            );
            assert_eq!(dsp.0, [(255, false)]);
            assert!(held.iter().all(Option::is_none));
        }
    }

    #[test]
    fn wildcard_note_off_and_keyed_choke_dispatch_only_the_matched_notes() {
        let mut dsp = NoteProbe::default();
        let mut held = [None; 128];
        for (key, id) in [(60, 91), (67, 92)] {
            apply_note(
                &mut dsp,
                &mut held,
                NoteEvent::NoteOn {
                    timing: 0,
                    channel: Channel::Number(2),
                    key: Key::Number(key),
                    voice_id: VoiceID::ID(id),
                    velocity: 1.0,
                },
            );
        }
        apply_note(
            &mut dsp,
            &mut held,
            NoteEvent::NoteOff {
                timing: 4,
                channel: Channel::Number(2),
                key: Key::Wildcard,
                voice_id: VoiceID::ID(91),
                velocity: 0.0,
            },
        );
        apply_note(
            &mut dsp,
            &mut held,
            NoteEvent::Choke {
                timing: 5,
                channel: Channel::Number(2),
                key: Key::Number(67),
                voice_id: VoiceID::ID(92),
            },
        );
        assert_eq!(dsp.0, [(60, false), (67, true)]);
    }
}
