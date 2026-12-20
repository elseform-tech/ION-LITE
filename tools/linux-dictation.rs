//! One offline dictation session. The desktop owns stdin and consumes JSON lines.
use std::ffi::{CStr, CString, c_char, c_ulong, c_void};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::mpsc::{self, TryRecvError};

type Handle = *mut c_void;

#[link(name = "vosk")]
unsafe extern "C" {
    fn vosk_set_log_level(level: i32);
    fn vosk_model_new(path: *const c_char) -> Handle;
    fn vosk_model_free(model: Handle);
    fn vosk_recognizer_new(model: Handle, rate: f32) -> Handle;
    fn vosk_recognizer_free(rec: Handle);
    fn vosk_recognizer_accept_waveform_s(rec: Handle, samples: *const i16, len: i32) -> i32;
    fn vosk_recognizer_partial_result(rec: Handle) -> *const c_char;
    fn vosk_recognizer_result(rec: Handle) -> *const c_char;
    fn vosk_recognizer_final_result(rec: Handle) -> *const c_char;
}

#[repr(C)]
struct DeviceInfo {
    version: i32,
    name: *const c_char,
    api: i32,
    inputs: i32,
    outputs: i32,
    latencies: [f64; 4],
    rate: f64,
}

#[link(name = "libportaudio.so.2", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn Pa_Initialize() -> i32;
    fn Pa_Terminate() -> i32;
    fn Pa_GetDefaultInputDevice() -> i32;
    fn Pa_GetDeviceInfo(index: i32) -> *const DeviceInfo;
    fn Pa_OpenDefaultStream(
        stream: *mut Handle,
        inputs: i32,
        outputs: i32,
        format: c_ulong,
        rate: f64,
        frames: c_ulong,
        callback: Handle,
        data: Handle,
    ) -> i32;
    fn Pa_StartStream(stream: Handle) -> i32;
    fn Pa_ReadStream(stream: Handle, samples: Handle, frames: c_ulong) -> i32;
    fn Pa_CloseStream(stream: Handle) -> i32;
}

const DEVICE: &str = "No microphone available. Connect one and select it in Sound settings.";
const MODEL: &str =
    "Could not load the speech model. Move any custom model aside to use bundled English.";
const SPEECH: &str = "Speech recognition stopped. Review your draft and try again.";
type Result<T> = std::result::Result<T, &'static str>;

fn emit(state: &str, quoted: &str) -> Result<()> {
    writeln!(io::stdout().lock(), r#"["{state}",{quoted}]"#).map_err(|_| SPEECH)
}

// Default Vosk results contain one JSON string field. Preserve its escapes verbatim.
unsafe fn phrase(ptr: *const c_char, key: &str) -> Result<String> {
    if ptr.is_null() {
        return Err(SPEECH);
    }
    // Vosk owns this NUL-terminated buffer until the next recognizer call.
    let json = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| SPEECH)?;
    let (field, value) = json
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .and_then(|s| s.split_once(':'))
        .ok_or(SPEECH)?;
    let value = value.trim();
    if field.trim() != key || value.len() > 256 * 1024 {
        return Err(SPEECH);
    }
    let inner = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or(SPEECH)?;
    let mut escaped = false;
    for b in inner.bytes() {
        if b < 32 || (b == b'"' && !escaped) {
            return Err(SPEECH);
        }
        escaped = b == b'\\' && !escaped;
    }
    if escaped {
        return Err(SPEECH);
    }
    Ok(value.to_owned())
}

fn listen(stream: Handle, rec: Handle, frames: usize) -> Result<Option<String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut command = [0; 5];
        if io::stdin().read_exact(&mut command).is_ok() && &command == b"stop\n" {
            let _ = tx.send(());
        }
    });
    let mut samples = vec![0i16; frames];
    let mut last = String::new();
    let mut blocks = 0;
    emit("listening", "\"\"")?;
    // Both handles stay live throughout capture. Each read fills one mono i16 block.
    unsafe {
        loop {
            match rx.try_recv() {
                Err(TryRecvError::Disconnected) => return Ok(None),
                Ok(()) => {
                    let text = phrase(vosk_recognizer_final_result(rec), "\"text\"")?;
                    return Ok(Some(if text == "\"\"" && !last.is_empty() {
                        last
                    } else {
                        text
                    }));
                }
                Err(TryRecvError::Empty) => (),
            }
            if Pa_ReadStream(stream, samples.as_mut_ptr().cast(), frames as c_ulong) != 0 {
                return Err("Audio capture was interrupted. Check your microphone and try again.");
            }
            blocks += 1;
            match vosk_recognizer_accept_waveform_s(rec, samples.as_ptr(), frames as i32) {
                // Keep partial decoding at 10 Hz. Endpoints and Stop never wait for it.
                0 if blocks < 5 => continue,
                0 => {
                    let text = phrase(vosk_recognizer_partial_result(rec), "\"partial\"")?;
                    if text != "\"\"" && text != last {
                        emit("partial", &text)?;
                        last = text;
                    }
                }
                1 => {
                    let text = phrase(vosk_recognizer_result(rec), "\"text\"")?;
                    if text != "\"\"" {
                        last = text;
                    }
                    if !last.is_empty() {
                        emit("segment", &last)?;
                    }
                    last.clear();
                }
                _ => return Err(SPEECH),
            }
            blocks = 0;
        }
    }
}

fn run() -> Result<Option<String>> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or(MODEL)?);
    if args.next().is_some() || !path.is_absolute() || !path.is_dir() {
        return Err(MODEL);
    }
    let path = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| MODEL)?;
    // Single owner. Close the stream and release the decoder before publishing a terminal event.
    unsafe {
        if Pa_Initialize() != 0 {
            return Err(DEVICE);
        }
        let mut stream = null_mut();
        let mut model = null_mut();
        let mut rec = null_mut();
        let result = (|| {
            let info = Pa_GetDeviceInfo(Pa_GetDefaultInputDevice())
                .as_ref()
                .ok_or(DEVICE)?;
            if info.inputs < 1 || !(16000.0..=384000.0).contains(&info.rate) {
                return Err(DEVICE);
            }
            let rate = info.rate;
            vosk_set_log_level(-1);
            model = vosk_model_new(path.as_ptr());
            if model.is_null() {
                return Err(MODEL);
            }
            rec = vosk_recognizer_new(model, rate as f32);
            if rec.is_null() {
                return Err(MODEL);
            }
            const PA_INT16: c_ulong = 8;
            // Stop is checked between blocking reads. Capture 20 ms at a time.
            let frames = rate as usize / 50;
            if Pa_OpenDefaultStream(
                &mut stream,
                1,
                0,
                PA_INT16,
                rate,
                frames as c_ulong,
                null_mut(),
                null_mut(),
            ) != 0
            {
                stream = null_mut(); // Undefined output on failure.
                return Err(DEVICE);
            }
            if Pa_StartStream(stream) != 0 {
                return Err(DEVICE);
            }
            listen(stream, rec, frames)
        })();
        if !stream.is_null() {
            Pa_CloseStream(stream);
        }
        if !rec.is_null() {
            vosk_recognizer_free(rec);
        }
        if !model.is_null() {
            vosk_model_free(model);
        }
        Pa_Terminate();
        result
    }
}

fn main() {
    match run() {
        Ok(Some(text)) => {
            let _ = emit("final", &text);
        }
        Ok(None) => (),
        Err(message) => {
            let _ = emit("error", &format!("\"{message}\""));
        }
    }
}
