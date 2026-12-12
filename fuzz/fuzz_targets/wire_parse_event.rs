//! Target fuzz protokol wire (W5/R6): parser `parse_event` tidak boleh
//! panik atau membaca di luar batas untuk input apa pun.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let _ = transcendence_core::wire::parse_event(&s);
});
