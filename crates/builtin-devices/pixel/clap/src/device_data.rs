//! Pixel's device data (#424, #421): the six step sequences and the wave as the arrays of the
//! `org.klang-studio.komponist.device-data` extension, the template actions of its two menus, and
//! the playhead of every voice as the `steps` signal tap (`STEP_POSITIONS`).
//!
//! Every callback runs on the CLAP main thread and may run while audio is processing: edits hand
//! a whole new table set to the processor through the engine's [`DataHandle`] (no lock and no
//! allocation on the audio thread), and the playheads are relaxed atomics the processor writes at
//! the end of every block.

use std::ffi::c_void;

use clap_sys::plugin::clap_plugin;
use komponist_i18n::Lang;
use komponist_model::params::ParamId;
use komponist_native_clap_sdk::device_data::{
    Array, DataSource, Edit, EditStatus, OwnState, Request, Snapshot,
};
use komponist_native_clap_sdk::signal_taps::{
    Descriptor, Extension, MAX_STEP_FRAME, STEP_POSITIONS, StepPositions,
};
use komponist_native_clap_sdk::{DataArray, DataFormat, DataMode, DataStyle, Labels};
use komponist_pixel::actions::{self, Action};
use komponist_pixel::data::{LANES, STEPS, VOICES, WAVE_LEN};
use komponist_pixel::params::{lane, lane_key, shape};
use komponist_pixel::{Data, Lane, display_wave, sequence_array};
use nice_plug::prelude::PluginState;
use nice_plug::wrapper::clap::Wrapper;

use super::{PixelParams, PixelPlugin, saved_parameter};

/// The index of the wave in the arrays; the lanes come first, in [`Lane::ALL`] order.
const WAVE: usize = LANES;
/// The arrays: six lanes and the wave.
const ARRAYS: usize = LANES + 1;

/// The signal tap with the playheads, named by the step graph's `playheads` role.
pub const STEPS_TAP: &str = "steps";
const TAP: Descriptor = Descriptor::new(STEPS_TAP, STEP_POSITIONS, 1, 2 * MAX_STEP_FRAME as u32);

/// The array declarations of the layout, in snapshot order.
pub fn arrays() -> Vec<DataArray> {
    let labels = |text: fn(Lang) -> &'static str| -> Labels {
        Lang::ALL
            .into_iter()
            .map(|lang| (lang.code().into(), text(lang).into()))
            .collect()
    };
    let same = |text: &str| -> Labels { [("en".into(), text.into())].into() };
    let array = |lane: Lane, style: DataStyle| {
        let (min, max) = lane.range();
        DataArray {
            key: sequence_array(lane),
            len: STEPS as u16,
            min: i16::from(min),
            max: i16::from(max),
            default: 0,
            style: Some(style),
            format: None,
            modes: Vec::new(),
            rows: Vec::new(),
        }
    };
    let mut lanes: Vec<DataArray> = vec![
        array(Lane::Vol, DataStyle::Stack),
        // Offset shows −12 … +24 semitones, Fixed the notes from C−1 (§3.3).
        DataArray {
            modes: vec![
                DataMode {
                    min: -12,
                    max: 24,
                    format: None,
                },
                DataMode {
                    min: 0,
                    max: 127,
                    format: Some(DataFormat::Note),
                },
            ],
            ..array(Lane::Arp, DataStyle::Value)
        },
        array(Lane::Pitch, DataStyle::Bipolar),
        array(Lane::Fine, DataStyle::Bipolar),
        DataArray {
            rows: vec![
                labels(Lang::label_pixel_row_pulse),
                labels(Lang::label_pixel_row_triangle),
                labels(Lang::label_pixel_row_custom),
                labels(Lang::label_pixel_row_noise_long),
                labels(Lang::label_pixel_row_noise_short),
            ],
            ..array(Lane::Shape, DataStyle::Rows)
        },
        // Pulse width rows are the widths in percent, notation in every language; Alt-click
        // resets a step to 50 %.
        DataArray {
            default: 2,
            rows: ["12.5", "25", "50", "75"].map(same).to_vec(),
            ..array(Lane::Pw, DataStyle::Rows)
        },
    ];
    lanes.push(DataArray {
        key: komponist_pixel::WAVE_ARRAY.into(),
        len: WAVE_LEN as u16,
        min: 0,
        max: 15,
        default: 8,
        style: None,
        format: None,
        modes: Vec::new(),
        rows: Vec::new(),
    });
    lanes
}

impl PixelParams {
    fn plain(&self, id: &str) -> f64 {
        self.bindings.plain_value_by_id(id).unwrap_or_default()
    }

    /// The shape the oscillator plays (the wave graph is drawable only for the custom one).
    fn shape(&self) -> usize {
        self.plain("shape").round().max(0.0) as usize
    }

    /// The values of every array: the lanes' steps and the 32 values the oscillator plays.
    fn arrays(&self, data: &Data) -> Vec<Array> {
        let mut arrays: Vec<Array> = Lane::ALL
            .into_iter()
            .map(|lane| Array {
                editable: true,
                values: data.sequence(lane).iter().map(|v| i16::from(*v)).collect(),
            })
            .collect();
        let wave = display_wave(
            self.shape(),
            self.plain("pulse_width").round().max(0.0) as usize,
            self.plain("noise_mode") >= 0.5,
            &data.wave,
        );
        arrays.push(Array {
            editable: self.shape() == shape::CUSTOM,
            values: wave.iter().map(|v| i16::from(*v)).collect(),
        });
        arrays
    }

    /// Writes `values` from step `offset` into a copy of `data`; `None` for a range or a value
    /// outside the array.
    fn written(&self, data: &Data, array: usize, offset: usize, values: &[i16]) -> Option<Data> {
        let mut next = *data;
        if array == WAVE {
            let samples = next
                .wave
                .get_mut(offset..offset.checked_add(values.len())?)?;
            for (sample, value) in samples.iter_mut().zip(values) {
                *sample = u8::try_from(*value).ok().filter(|v| *v <= 15)?;
            }
            return Some(next);
        }
        let lane = *Lane::ALL.get(array)?;
        let (min, max) = lane.range();
        let steps = next.seq[lane.index()].get_mut(offset..offset.checked_add(values.len())?)?;
        for (step, value) in steps.iter_mut().zip(values) {
            *step = i8::try_from(*value)
                .ok()
                .filter(|v| (min..=max).contains(v))?;
        }
        Some(next)
    }

    /// Runs template action `id`: its values into a copy of `data`, and the parameters it sets
    /// (`(model id, plain value)`).
    fn template(&self, data: &Data, id: u32) -> Option<(Data, Vec<(String, f64)>)> {
        let mut next = *data;
        match actions::action(id)? {
            Action::Wave(wave) => {
                next.wave = *wave;
                Some((next, Vec::new()))
            }
            Action::Sequence(lane, template) => {
                next.set_sequence(lane, template.values);
                let mut settings = template.settings(lane).to_vec();
                if let Some(release) = template.raised_release(self.plain("release")) {
                    settings.push(("release".into(), release));
                }
                Some((next, settings))
            }
        }
    }
}

/// Sets the parameters `settings` (model id, plain value) in the instance's state; true when
/// the wrapper took it.
fn set_parameters(state: &dyn OwnState, settings: &[(String, f64)]) -> bool {
    let spec = &komponist_pixel::SPEC;
    let mut object: PluginState = state.get();
    for (id, plain) in settings {
        let Some(info) = spec.params().iter().find(|info| info.id.as_str() == id) else {
            return false;
        };
        let Ok(value) = serde_json::from_value(saved_parameter(info, *plain)) else {
            return false;
        };
        object.params.insert(id.clone(), value);
    }
    state.set(object)
}

impl DataSource for PixelParams {
    fn snapshot(&self) -> Snapshot {
        let (revision, data) = self.handle.snapshot();
        Snapshot {
            revision,
            arrays: self.arrays(&data),
        }
    }

    fn edit(&self, request: &Request, state: &dyn OwnState) -> EditStatus {
        let (revision, data) = self.handle.snapshot();
        if request.revision != revision {
            return EditStatus::Stale;
        }
        let (next, settings) = match &request.edit {
            Edit::Write {
                array,
                offset,
                values,
            } => {
                let array = usize::from(*array);
                if array == WAVE && self.shape() != shape::CUSTOM {
                    return EditStatus::Unavailable;
                }
                match self.written(&data, array, usize::from(*offset), values) {
                    Some(next) => (next, Vec::new()),
                    None => return EditStatus::Invalid,
                }
            }
            Edit::Action { id } => match self.template(&data, *id) {
                Some(result) => result,
                None => return EditStatus::Invalid,
            },
        };
        let unchanged_settings = settings.iter().all(|(id, plain)| {
            self.bindings
                .plain_value_by_id(id)
                .is_some_and(|current| (current - plain).abs() < 1e-9)
        });
        if next == data && unchanged_settings {
            return EditStatus::Unchanged;
        }
        self.handle.set_data(next);
        // A state the wrapper could not take keeps the old settings: the values still changed,
        // and the host captures the state as it is.
        if !unchanged_settings {
            set_parameters(state, &settings);
        }
        EditStatus::Applied
    }
}

/// The `org.klang-studio.komponist.signal-taps` table: one tap, the playheads.
pub fn signal_taps() -> *const c_void {
    let table: &'static Extension = &Extension {
        count: Some(tap_count),
        info: Some(tap_info),
        begin: Some(tap_begin),
        read: Some(tap_read),
    };
    std::ptr::from_ref(table).cast()
}

unsafe extern "C" fn tap_count(_: *const c_void) -> u32 {
    1
}

unsafe extern "C" fn tap_info(_: *const c_void, index: u32, out: *mut Descriptor) -> u32 {
    if index != 0 || out.is_null() {
        return 0;
    }
    // SAFETY: The caller supplies one writable descriptor.
    unsafe { out.write(TAP) };
    1
}

unsafe extern "C" fn tap_begin(_: *const c_void, _: u32) {}

unsafe extern "C" fn tap_read(
    plugin: *const c_void,
    index: u32,
    out: *mut f32,
    capacity: u32,
) -> u32 {
    if plugin.is_null() || index != 0 || out.is_null() || (capacity as usize) < MAX_STEP_FRAME {
        return 0;
    }
    // SAFETY: The table is registered for this live instance of the wrapper; reading the
    // playheads only loads atomics, and the host supplies `capacity` writable floats.
    unsafe {
        Wrapper::<PixelPlugin>::with_custom_extension_data::<PixelParams, _>(
            plugin.cast::<clap_plugin>(),
            |params| {
                let frame = std::slice::from_raw_parts_mut(out, MAX_STEP_FRAME);
                StepPositions::write(frame, VOICES, ARRAYS, |array, voice| {
                    Lane::ALL
                        .get(array)
                        .and_then(|lane| params.handle.step(voice, *lane))
                        .map(u16::from)
                })
            },
        )
    }
    .map_or(0, |written| written as u32)
}

/// The parameter alternates of the layout: each lane's tempo shows its note value while synced.
pub fn tempo_alternates() -> Vec<(ParamId, (ParamId, ParamId))> {
    Lane::ALL
        .into_iter()
        .map(|l| {
            (
                ParamId::new(lane_key(l, lane::RATE)),
                (
                    ParamId::new(lane_key(l, lane::DIV)),
                    ParamId::new(lane_key(l, lane::SYNC)),
                ),
            )
        })
        .collect()
}
