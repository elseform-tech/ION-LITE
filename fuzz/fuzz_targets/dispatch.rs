#![no_main]

#[path = "../check.rs"]
mod check;

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    if let Ok(case) = serde_json::from_slice(bytes) {
        check::dispatch(&case);
    }
});
