//! The source selection and rows for the track audio-input chooser.

use komponist_audio::{InputConfig, InputDeviceInfo};
use komponist_model::{AudioInput, HardwareInput, Project, Track, TrackId};

use super::NamedJackInput;

/// Popover memory stores a device identity so it survives reordering or a refreshed inventory.
#[derive(Clone)]
pub(super) enum ChooserSource {
    Buses,
    Jack,
    Device(InputConfig),
}

pub(super) struct ChooserModel {
    pub devices: Vec<InputDeviceInfo>,
    pub jack_choices: Option<[Vec<NamedJackInput>; 2]>,
    pub initial_source: usize,
    configured_device: Option<usize>,
}

impl ChooserModel {
    pub fn new(
        devices: Vec<InputDeviceInfo>,
        jack_choices: Option<[Vec<NamedJackInput>; 2]>,
        config: Option<&InputConfig>,
        track_input: AudioInput,
        saved_source: Option<&ChooserSource>,
    ) -> Self {
        let configured_device = config.and_then(|config| config.device_index(&devices));
        let initial = if matches!(track_input, AudioInput::Bus(_)) {
            devices.len()
        } else {
            configured_device
                .or_else(|| InputConfig::default().device_index(&devices))
                .unwrap_or(0)
        };
        let initial_source = saved_source
            .and_then(|source| match source {
                ChooserSource::Buses => Some(devices.len()),
                ChooserSource::Jack if jack_choices.is_some() && !devices.is_empty() => Some(0),
                ChooserSource::Device(config) if jack_choices.is_none() => {
                    config.device_index(&devices)
                }
                _ => None,
            })
            .unwrap_or(initial);
        Self {
            devices,
            jack_choices,
            initial_source,
            configured_device,
        }
    }

    pub fn bus_source_index(&self) -> usize {
        self.devices.len()
    }

    pub fn source_at(&self, index: usize) -> ChooserSource {
        if index == self.bus_source_index() {
            ChooserSource::Buses
        } else if self.jack_choices.is_some() {
            ChooserSource::Jack
        } else {
            ChooserSource::Device(device_config(&self.devices[index]))
        }
    }

    pub fn rows<'a>(&'a self, project: &'a Project, track: TrackId, source: usize) -> Rows<'a> {
        if source == self.bus_source_index() {
            let allowed = komponist_model::routing::input_sources(project, track);
            Rows::Buses(
                project
                    .tracks
                    .iter()
                    .filter(|bus| bus.is_bus())
                    .map(|bus| BusRow {
                        bus,
                        available: allowed.contains(&bus.id),
                    })
                    .collect(),
            )
        } else if let Some(groups) = &self.jack_choices {
            Rows::Jack(groups)
        } else {
            Rows::Device {
                device: &self.devices[source],
                current: self.configured_device == Some(source),
            }
        }
    }
}

pub(super) struct BusRow<'a> {
    pub bus: &'a Track,
    pub available: bool,
}

pub(super) enum Rows<'a> {
    Buses(Vec<BusRow<'a>>),
    Jack(&'a [Vec<NamedJackInput>; 2]),
    Device {
        device: &'a InputDeviceInfo,
        current: bool,
    },
}

impl Rows<'_> {
    /// Includes the headings that consume rows above nonempty JACK groups.
    pub fn len(&self) -> usize {
        match self {
            Self::Buses(buses) => buses.len(),
            Self::Jack(groups) => groups
                .iter()
                .filter(|group| !group.is_empty())
                .map(|group| group.len() + 1)
                .sum(),
            Self::Device { device, .. } => channel_inputs(device.channels).count(),
        }
    }
}

pub(super) fn channel_inputs(channels: u16) -> impl Iterator<Item = HardwareInput> {
    (0..channels)
        .map(|first| HardwareInput {
            first,
            stereo: false,
        })
        .chain(
            (0..channels.saturating_sub(1))
                .step_by(2)
                .map(|first| HardwareInput {
                    first,
                    stereo: true,
                }),
        )
}

pub(super) fn device_config(device: &InputDeviceInfo) -> InputConfig {
    InputConfig {
        device: Some(device.name.clone()),
        device_id: device.id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use komponist_audio::DeviceId;
    use komponist_model::edits;

    use super::*;
    use crate::views::audio_inputs::jack_input_choices;

    fn device(id: &str, name: &str, channels: u16, is_default: bool) -> InputDeviceInfo {
        InputDeviceInfo {
            id: Some(DeviceId(id.into())),
            name: name.into(),
            channels,
            is_default,
            sample_rate: 48_000,
        }
    }

    #[test]
    fn chooser_uses_configured_device_else_default_or_first_device() {
        let microphone = device("mic", "Microphone", 1, false);
        let interface = device("interface", "Interface", 3, true);
        let configured = device_config(&microphone);
        let model = ChooserModel::new(
            vec![microphone.clone(), interface.clone()],
            None,
            Some(&configured),
            AudioInput::None,
            None,
        );
        assert_eq!(model.initial_source, 0);

        let missing = device_config(&device("missing", "Removed device", 2, false));
        let model = ChooserModel::new(
            vec![microphone.clone(), interface],
            None,
            Some(&missing),
            AudioInput::None,
            None,
        );
        assert_eq!(model.initial_source, 1);

        let model = ChooserModel::new(vec![microphone], None, None, AudioInput::None, None);
        assert_eq!(model.initial_source, 0);
    }

    #[test]
    fn chooser_restores_device_by_identity_after_refresh_and_discards_removed_selection() {
        let interface = device("interface", "Interface", 3, false);
        let microphone = device("mic", "Microphone", 1, true);
        let config = device_config(&microphone);
        let saved = ChooserModel::new(
            vec![interface, microphone.clone()],
            None,
            Some(&config),
            AudioInput::None,
            None,
        )
        .source_at(0);

        let project = Project::new("Chooser");
        let (project, track) =
            edits::add_audio_track(&project, edits::NewAudioTrack::default()).unwrap();
        let model = ChooserModel::new(
            vec![microphone.clone(), device("interface", "Renamed", 3, false)],
            None,
            Some(&config),
            AudioInput::None,
            Some(&saved),
        );
        assert_eq!(model.initial_source, 1);
        let rows = model.rows(&project, track, model.initial_source);
        assert_eq!(rows.len(), 4);
        let Rows::Device { device, current } = rows else {
            panic!("expected rows for the refreshed device");
        };
        assert!(!current);
        assert_eq!(device.name, "Renamed");
        assert_eq!(
            channel_inputs(device.channels)
                .map(|input| (input.first, input.stereo))
                .collect::<Vec<_>>(),
            [(0, false), (1, false), (2, false), (0, true)],
        );

        let model = ChooserModel::new(
            vec![microphone],
            None,
            Some(&config),
            AudioInput::None,
            Some(&saved),
        );
        assert_eq!(model.initial_source, 0);
        assert!(matches!(
            model.rows(&project, track, model.initial_source),
            Rows::Device { current: true, .. }
        ));
    }

    #[test]
    fn chooser_shows_buses_in_project_order_and_keeps_looping_buses_disabled() {
        let (project, track) =
            edits::add_audio_track(&Project::new("Chooser"), edits::NewAudioTrack::default())
                .unwrap();
        let (project, looping) =
            edits::add_bus(&project, edits::NewBus::group(vec![track])).unwrap();
        let (project, allowed) = edits::add_bus(&project, edits::NewBus::default()).unwrap();

        let model = ChooserModel::new(
            vec![device("mic", "Microphone", 1, true)],
            None,
            None,
            AudioInput::Bus(allowed),
            None,
        );
        assert_eq!(model.initial_source, model.bus_source_index());
        let rows = model.rows(&project, track, model.initial_source);
        assert_eq!(rows.len(), 2);
        let Rows::Buses(buses) = rows else {
            panic!("expected bus rows");
        };
        let actual: Vec<_> = buses
            .iter()
            .map(|row| (row.bus.id, row.available))
            .collect();
        let expected: Vec<_> = project
            .tracks
            .iter()
            .filter(|bus| bus.is_bus())
            .map(|bus| (bus.id, bus.id != looping))
            .collect();
        assert_eq!(actual, expected);

        let no_devices = ChooserModel::new(Vec::new(), None, None, AudioInput::None, None);
        assert_eq!(no_devices.initial_source, no_devices.bus_source_index());
    }

    #[test]
    fn chooser_counts_jack_headings_and_discards_jack_selection_when_ports_disappear() {
        use komponist_audio::{JackCaptureChannel, JackDirection, JackPort};

        let (project, track) =
            edits::add_audio_track(&Project::new("Chooser"), edits::NewAudioTrack::default())
                .unwrap();
        let sources: Vec<_> = [true, false, true]
            .into_iter()
            .enumerate()
            .map(|(index, connected)| JackCaptureChannel {
                port: JackPort {
                    name: format!("System:capture_{index}"),
                    alias: None,
                    direction: JackDirection::Capture,
                },
                connected,
            })
            .collect();
        let model = ChooserModel::new(
            vec![device("jack", "JACK", 3, true)],
            Some(jack_input_choices(&sources)),
            None,
            AudioInput::None,
            Some(&ChooserSource::Jack),
        );
        let rows = model.rows(&project, track, model.initial_source);
        assert_eq!(rows.len(), 6);
        let Rows::Jack([mono, stereo]) = rows else {
            panic!("expected JACK channel groups");
        };
        assert_eq!(mono.len(), 3);
        assert_eq!(stereo.len(), 1);
        assert!(!stereo[0].available);
        assert!(matches!(
            model.source_at(model.initial_source),
            ChooserSource::Jack
        ));

        let no_ports = ChooserModel::new(
            Vec::new(),
            Some(jack_input_choices(&[])),
            None,
            AudioInput::None,
            Some(&ChooserSource::Jack),
        );
        assert_eq!(no_ports.initial_source, no_ports.bus_source_index());
        assert!(matches!(
            no_ports.rows(&project, track, no_ports.initial_source),
            Rows::Buses(_)
        ));
    }
}
