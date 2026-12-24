//! Native Win32 voice engine for Sable:
//! - Event-driven WASAPI capture (`mic`)
//! - 1024-point radix-2 FFT 28-band acoustic spectrum (`bands`)
//! - Direct Win32 Credential Manager secret storage (`secrets`)
//! - Pure WinHTTP OpenRouter STT + Ask/Web-Search client (`http`)
//! - Windows SpeechSynthesizer + WASAPI render (`tts`)
//! - Zero-idle-thread voice pipeline (`pipeline`)
//! - The closed list of what Ask can do on this PC (`acts`)
//! - What a person's own words ask of it, read without a model
//!   (`understand`, with `apps` and `links` for the names)
//! - How a model picks from that list, and what holds it (`task`, `turns`)
//! - How long each stage takes, for whoever asks for it (`trace`)

pub mod acts;
pub mod apps;
pub mod bands;
pub mod cleanup;
pub mod connectors;
pub mod context;
pub mod desktop;
pub mod hands;
pub mod links;
pub mod live_stream;
pub mod local;
pub mod memory;
mod sapi;
pub mod spoken_settings;
pub mod task;
pub mod trace;
pub mod turns;
pub mod understand;

pub(crate) fn simulated() -> bool {
    cfg!(test)
        || std::env::args_os()
            .skip(1)
            .any(|a| a.to_string_lossy().contains("proof"))
}
pub mod http;
pub mod mic;
pub mod names;
pub mod pipeline;
pub mod research;
pub mod secrets;
pub mod tts;
mod whole;
