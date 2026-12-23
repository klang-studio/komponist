//! A Standard MIDI File: import, the promises of the result, export and re-import.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| komponist_model::midi_file::check_bytes(data));
