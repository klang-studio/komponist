//! The embedded recordings and their decoding (non-RT).

use super::SOURCE_RATE;

mod files {
    include!(concat!(env!("OUT_DIR"), "/files.rs"));
}

/// The compressed size of the embedded recordings.
#[cfg(test)]
pub fn embedded_bytes() -> usize {
    files::FILES.iter().map(|(_, b)| b.len()).sum()
}

pub(super) fn embedded(name: &str) -> Result<&'static [u8], String> {
    files::FILES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|f| f.1)
        .ok_or_else(|| format!("recording {name} is missing"))
}

/// Decodes a 16- or 24-bit integer WAV file at [`SOURCE_RATE`] to mono (the channels' mean).
pub(super) fn decode_wav(data: &'static [u8]) -> Result<Vec<f32>, String> {
    let mut r = hound::WavReader::new(std::io::Cursor::new(data)).map_err(|e| e.to_string())?;
    let spec = r.spec();
    let bits = spec.bits_per_sample;
    if spec.sample_rate != SOURCE_RATE as u32
        || spec.sample_format != hound::SampleFormat::Int
        || !(bits == 16 || bits == 24)
    {
        return Err(format!(
            "{} Hz, {bits} bit; expected 44100 Hz, 16 or 24 bit integer",
            spec.sample_rate
        ));
    }
    let ch = usize::from(spec.channels.max(1));
    let scale = 1.0 / (ch as f32 * (1u32 << (bits - 1)) as f32);
    let s: Vec<i32> = r
        .samples::<i32>()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(s.chunks(ch)
        .map(|c| c.iter().map(|&v| v as f32).sum::<f32>() * scale)
        .collect())
}

pub(super) fn decode_file(name: &str) -> Result<Vec<i16>, String> {
    let data = embedded(name)?;
    decode(data).map_err(|e| format!("{name}.flac: {e}"))
}

/// Decodes a mono 44.1 kHz FLAC file to 16-bit samples.
fn decode(data: &'static [u8]) -> Result<Vec<i16>, String> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    if !data.starts_with(b"fLaC") {
        return Err("not a FLAC file (fetch the recordings with `git lfs pull`)".into());
    }
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(data)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let (id, mut decoder) = {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("no audio track")?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("no audio parameters")?;
        if params.sample_rate != Some(SOURCE_RATE as u32) {
            return Err(format!("rate {:?}, expected 44100", params.sample_rate));
        }
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        (track.id, decoder)
    };
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let mut out = Vec::new();
    while let Some(packet) = format.next_packet().map_err(|e| e.to_string())? {
        if packet.track_id != id {
            continue;
        }
        let buf = decoder.decode(&packet).map_err(|e| e.to_string())?;
        buf.copy_to_vecs_planar::<f32>(&mut planar);
        let Some(first) = planar.first() else {
            continue;
        };
        out.extend(
            first
                .iter()
                .map(|x| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16),
        );
    }
    if out.is_empty() {
        return Err("no audio".into());
    }
    Ok(out)
}
