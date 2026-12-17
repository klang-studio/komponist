//! State and presets with `wave` and `seq`, the modified flag, and the templates' lane settings.

use super::*;
use crate::data::{SEQ_KEY, STEPS, WAVE_KEY, templates};
use crate::presets::{LIST, preset_data};
use crate::state::{decode_state, encode_state, loaded_preset, preset_state, with_data};

fn sample_data() -> Data {
    let mut data = Data::default();
    data.set_wave(&templates::BELL);
    data.set_sequence(Lane::Vol, &[15, 12, 9, 6, 3]);
    data.set_sequence(Lane::Arp, &[0, 4, 7, 127, -12]);
    data.set_sequence(Lane::Pitch, &[-64, 63, -1]);
    data.set_sequence(Lane::Fine, &[10, -20]);
    data.set_sequence(Lane::Shape, &[3, 1, 4]);
    data.set_sequence(Lane::Pw, &[0, 1, 2, 3]);
    // A value far past every length is kept too.
    data.seq[Lane::Pw.index()][STEPS - 1] = 2;
    data
}

#[test]
fn the_state_round_trips_with_wave_and_seq() {
    let mut values = SPEC.defaults();
    values[wire("vol_len")] = 3.0;
    values[wire("pitch_mode")] = 1.0;
    let data = sample_data();
    let state = encode_state(&values, &data);
    let (decoded, back) = decode_state(Some(&state)).unwrap();
    assert_eq!(decoded, values);
    assert_eq!(back, data, "steps past the length are kept");
    let json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    assert_eq!(json[WAVE_KEY].as_array().unwrap().len(), 32);
    assert_eq!(json[SEQ_KEY]["vol"], serde_json::json!([15, 12, 9, 6, 3]));
    assert_eq!(json[SEQ_KEY]["pw"].as_array().unwrap().len(), STEPS);
    // No state: the defaults and Init's data; values out of range are clamped.
    assert_eq!(
        decode_state(None).unwrap(),
        (SPEC.defaults(), Data::default())
    );
    let wild = br#"{"params":{},"wave":[99,-3],"seq":{"vol":[40,-1],"pitch":[200]}}"#;
    let (_, clamped) = decode_state(Some(wild)).unwrap();
    assert_eq!(clamped.wave[..3], [15, 0, 0]);
    assert_eq!(clamped.seq[Lane::Vol.index()][..2], [15, 0]);
    assert_eq!(clamped.seq[Lane::Pitch.index()][0], 63);
    // A knob turn keeps the data; a step edit keeps the parameters.
    let turned = SPEC
        .with_value(Some(&state), wire("vol_len") as u32, 5.0)
        .unwrap();
    assert_eq!(decode_state(Some(&turned)).unwrap().1, data);
    let edited = with_data(Some(&turned), &Data::default()).unwrap();
    let (values_after, data_after) = decode_state(Some(&edited)).unwrap();
    assert_eq!(values_after[wire("vol_len")], 5.0);
    assert_eq!(data_after, Data::default());
}

#[test]
fn presets_carry_their_data_and_the_flag_compares_it() {
    let old = encode_state(&SPEC.defaults(), &sample_data());
    for (index, preset) in LIST.iter().enumerate() {
        let state = preset_state(Some(&old), index).unwrap();
        let (values, data) = decode_state(Some(&state)).unwrap();
        assert_eq!(
            values,
            SPEC.preset_values(index).unwrap(),
            "{}",
            preset.name
        );
        assert_eq!(data, preset_data(index).unwrap(), "{}", preset.name);
        assert_eq!(
            loaded_preset(Some(&state)),
            Some((index, false)),
            "{}",
            preset.name
        );
    }
    let kick = LIST.iter().position(|p| p.name == "Kick").unwrap();
    let state = preset_state(None, kick).unwrap();
    // A step edit marks the preset modified, putting the value back clears it.
    let mut data = preset_data(kick).unwrap();
    data.seq[Lane::Vol.index()][1] = 3;
    let edited = with_data(Some(&state), &data).unwrap();
    assert_eq!(loaded_preset(Some(&edited)), Some((kick, true)));
    let restored = with_data(Some(&edited), &preset_data(kick).unwrap()).unwrap();
    assert_eq!(loaded_preset(Some(&restored)), Some((kick, false)));
    // So do the wave and the parameters.
    let mut data = preset_data(kick).unwrap();
    data.wave[0] = 9;
    let edited = with_data(Some(&state), &data).unwrap();
    assert_eq!(loaded_preset(Some(&edited)), Some((kick, true)));
    let turned = SPEC
        .with_value(Some(&state), wire("duo") as u32, 10.0)
        .unwrap();
    assert_eq!(loaded_preset(Some(&turned)), Some((kick, true)));
    // Values past a lane's length count too: they come back when the lane grows.
    let mut data = preset_data(kick).unwrap();
    data.seq[Lane::Vol.index()][60] = 7;
    let edited = with_data(Some(&state), &data).unwrap();
    assert_eq!(loaded_preset(Some(&edited)), Some((kick, true)));
    // No preset recorded: no flag.
    assert_eq!(loaded_preset(Some(&old)), None);
    assert!(preset_state(None, LIST.len()).is_none());
}

#[test]
fn templates_bring_their_lane_settings() {
    let major = templates::MAJOR;
    assert_eq!(major.values, [0, 4, 7]);
    assert_eq!(
        major.settings(Lane::Arp),
        [
            ("arp_len".to_owned(), 3.0),
            ("arp_loop_start".to_owned(), 1.0),
            ("arp_loop_end".to_owned(), 3.0),
            ("arp_release".to_owned(), 0.0),
        ]
    );
    let echo = templates::ECHO.settings(Lane::Vol);
    assert_eq!(echo[0], ("vol_len".to_owned(), 21.0));
    assert_eq!(echo[1].1, 0.0);
    assert_eq!(echo[3], ("vol_release".to_owned(), 5.0));
    let names = |list: &[crate::Template]| list.iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(
        names(&templates::VOLUME),
        ["pluck", "decay", "hold", "tremolo", "echo", "swell"]
    );
    assert_eq!(
        names(&templates::ARP),
        ["major", "minor", "major_7", "octave", "fifth"]
    );
    let waves: Vec<&str> = templates::WAVES.iter().map(|(id, _)| *id).collect();
    assert_eq!(waves, ["saw", "sine", "organ", "bass", "bell", "steps"]);
    // Every template fits its lane: values in range, settings inside the length.
    for (lane, list) in [
        (Lane::Vol, &templates::VOLUME[..]),
        (Lane::Arp, &templates::ARP[..]),
        (Lane::Pitch, &templates::PITCH[..]),
        (Lane::Fine, &templates::FINE[..]),
        (Lane::Shape, &templates::SHAPE[..]),
        (Lane::Pw, &templates::PW[..]),
    ] {
        for template in list {
            assert!(!template.is_empty() && template.len() <= STEPS);
            assert!(
                template
                    .values
                    .iter()
                    .all(|v| lane.clamp(i64::from(*v)) == *v)
            );
            let [_, (_, start), (_, end), (_, release)] = template.settings(lane);
            assert!(
                start <= end && end <= template.len() as f64,
                "{}",
                template.id
            );
            assert!(release <= template.len() as f64, "{}", template.id);
            let info = &SPEC.params()[wire(&crate::params::lane_key(lane, 0))];
            assert_eq!(info.id.as_str(), format!("{}_on", lane.key()));
        }
    }
    for (_, wave) in templates::WAVES {
        assert!(wave.iter().all(|v| *v <= 15));
        assert!(wave.contains(&0) && wave.contains(&15));
    }
}
