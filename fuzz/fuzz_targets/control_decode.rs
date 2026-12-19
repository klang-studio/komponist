//! A control message payload from the bridge (or the app): postcard, decoded by
//! `komponist_bridge_protocol::control::decode_message`.
#![no_main]

libfuzzer_sys::fuzz_target!(|payload: &[u8]| {
    komponist_bridge_protocol::control::check_payload(payload);
});
