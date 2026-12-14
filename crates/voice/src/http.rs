//! Pure WinHTTP OpenRouter client with zero third-party HTTP/TLS dependencies
//! and zero persistent threads or idle sockets.

use crate::{cleanup, secrets};
use platform_win::preferences::CleanupStyle;
use serde_json::{json, Value};
use std::ffi::c_void;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

pub const DEFAULT_STT_MODEL: &str = "cohere/transcribe-2";
pub const DEFAULT_ASK_MODEL: &str = "deepseek/deepseek-v4.1-flash";

const HOST: &str = "openrouter.ai";
const PORT: u16 = 443;
const REFERER: &str = "https://github.com/UnifiedOblivion/sable";
const TITLE: &str = "Sable";
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceError {
    NoKey,
    Unauthorized,
    NoCredits,
    Network(String),
    Api(u16, String),
}

impl std::fmt::Display for VoiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKey => write!(f, "No OpenRouter key · add in Settings > Voice"),
            Self::Unauthorized => write!(f, "OpenRouter rejected API key (401)"),
            Self::NoCredits => write!(f, "OpenRouter credit limit reached (402)"),
            Self::Network(m) => write!(f, "Network error: {m}"),
            Self::Api(code, m) => write!(f, "OpenRouter error {code}: {m}"),
        }
    }
}

pub struct SttRequest<'a> {
    pub model: &'a str,
    pub wav: &'a [u8],
}

pub struct AskRequest<'a> {
    pub model: &'a str,
    pub prompt: &'a str,
    pub web_search: bool,
}

pub struct CleanupRequest<'a> {
    pub model: &'a str,
    pub raw: &'a str,
    pub style: CleanupStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskReply {
    pub text: String,
    pub sources: Vec<(String, String)>,
}

/// Injectable transport trait so tests and `--phase2-proof` verify the complete
/// dictation / Ask / Web Search state machine without making live paid calls.
pub trait Transport: Send + Sync {
    fn transcribe(&self, req: &SttRequest<'_>) -> Result<String, VoiceError>;
    fn ask(&self, req: &AskRequest<'_>) -> Result<AskReply, VoiceError>;
    fn cleanup(&self, req: &CleanupRequest<'_>) -> Result<String, VoiceError> {
        Ok(cleanup::apply_local(req.raw, req.style))
    }
}

/// Production WinHTTP transport talking directly to OpenRouter over HTTPS.
#[derive(Default)]
pub struct WinHttpTransport;

/// RAII wrapper for WinHTTP `HINTERNET` handles so every socket/session closes on drop.
struct HInternet(*mut c_void);

impl Drop for HInternet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Build the OpenRouter `/api/v1/audio/transcriptions` JSON payload matching Vellum.
pub fn build_stt_payload(model: &str, wav: &[u8]) -> Value {
    json!({
        "model": model,
        "input_audio": {
            "data": base64_encode(wav),
            "format": "wav",
        },
        "temperature": 0,
        "response_format": "json",
    })
}

/// Build the OpenRouter `/api/v1/chat/completions` JSON payload for Ask & Web Search.
pub fn build_ask_payload(model: &str, prompt: &str, web_search: bool) -> Value {
    let system = if web_search {
        "You are Sable's concise desktop assistant. Answer accurately from the web search results in under 100 words. Avoid markdown clutter."
    } else {
        "You are Sable's concise desktop assistant. Answer clearly and directly in under 100 words."
    };
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt },
        ],
        "temperature": 0.2,
        "max_tokens": 500,
        "provider": { "sort": "latency" },
    });
    if web_search {
        body["plugins"] = json!([{ "id": "web", "max_results": 4 }]);
    }
    body
}

/// Build the OpenRouter `/api/v1/chat/completions` JSON payload for dictation cleanup styles.
pub fn build_cleanup_payload(model: &str, raw: &str, style: CleanupStyle) -> Value {
    json!({
        "model": model,
        "messages": [
            { "role": "system", "content": cleanup::cleanup_prompt(style) },
            { "role": "user", "content": raw },
        ],
        "temperature": 0.1,
        "max_tokens": 600,
        "provider": { "sort": "latency" },
    })
}

/// Collapse stray whitespace in raw STT transcripts.
pub fn clean_transcript(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(if ch == '\n' { '\n' } else { ' ' });
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

/// Parse an OpenRouter chat completion response JSON into `AskReply`.
pub fn parse_ask_response(v: &Value) -> AskReply {
    let msg = &v["choices"][0]["message"];
    let text = msg["content"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let mut sources = Vec::new();
    for a in msg["annotations"].as_array().into_iter().flatten() {
        if let Some(url) = a["url_citation"]["url"].as_str() {
            if !sources.iter().any(|(u, _): &(String, String)| u == url) {
                let title = a["url_citation"]["title"]
                    .as_str()
                    .unwrap_or(url)
                    .trim()
                    .to_owned();
                sources.push((url.to_owned(), title));
            }
        }
    }
    AskReply { text, sources }
}

fn post_json(path: &str, api_key: &str, body: &Value) -> Result<Value, VoiceError> {
    let payload = serde_json::to_vec(body)
        .map_err(|e| VoiceError::Network(format!("Serialize failed: {e}")))?;

    unsafe {
        let mut raw_session = WinHttpOpen(
            w!("Sable/0.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if raw_session.is_null() {
            raw_session = WinHttpOpen(
                w!("Sable/0.1"),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if raw_session.is_null() {
            return Err(VoiceError::Network("WinHttpOpen failed".into()));
        }
        let session = HInternet(raw_session);
        let _ = WinHttpSetTimeouts(session.0, 5_000, 5_000, 30_000, 45_000);

        let host_w = HSTRING::from(HOST);
        let raw_conn = WinHttpConnect(session.0, &host_w, PORT, 0);
        if raw_conn.is_null() {
            return Err(VoiceError::Network("WinHttpConnect failed".into()));
        }
        let conn = HInternet(raw_conn);

        let path_w = HSTRING::from(path);
        let raw_req = WinHttpOpenRequest(
            conn.0,
            w!("POST"),
            &path_w,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if raw_req.is_null() {
            return Err(VoiceError::Network("WinHttpOpenRequest failed".into()));
        }
        let req = HInternet(raw_req);

        // Attach headers in memory without logging or formatting the Bearer value.
        let mut headers = format!(
            "Content-Type: application/json\r\nAuthorization: Bearer {api_key}\r\nHTTP-Referer: {REFERER}\r\nX-OpenRouter-Title: {TITLE}\r\nX-Title: {TITLE}\r\n"
        );
        let headers_w: Vec<u16> = headers.encode_utf16().collect();
        // Scrub the UTF-8 header buffer promptly.
        for b in headers.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
        let add_res = WinHttpAddRequestHeaders(
            req.0,
            &headers_w,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );
        drop(headers_w);
        if add_res.is_err() {
            return Err(VoiceError::Network("Failed to set HTTP headers".into()));
        }

        let len = payload.len() as u32;
        if WinHttpSendRequest(req.0, None, Some(payload.as_ptr().cast()), len, len, 0).is_err() {
            return Err(VoiceError::Network("Could not reach OpenRouter".into()));
        }

        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()).is_err() {
            return Err(VoiceError::Network("No response from OpenRouter".into()));
        }

        let mut status_code = 0u32;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status_code).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| VoiceError::Network("Could not read HTTP status".into()))?;

        let mut resp_bytes = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail).is_err() || avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(MAX_RESPONSE_BYTES.saturating_sub(resp_bytes.len()));
            if to_read == 0 {
                break;
            }
            let start = resp_bytes.len();
            resp_bytes.resize(start + to_read, 0);
            let mut read = 0u32;
            if WinHttpReadData(
                req.0,
                resp_bytes[start..].as_mut_ptr().cast(),
                to_read as u32,
                &mut read,
            )
            .is_err()
            {
                return Err(VoiceError::Network("Error reading HTTP response".into()));
            }
            resp_bytes.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }

        let status = status_code as u16;
        let text = String::from_utf8_lossy(&resp_bytes);
        match status {
            200..=299 => serde_json::from_str::<Value>(&text)
                .map_err(|e| VoiceError::Api(status, format!("Invalid JSON: {e}"))),
            401 => Err(VoiceError::Unauthorized),
            402 => Err(VoiceError::NoCredits),
            _ => {
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| text.chars().take(180).collect());
                Err(VoiceError::Api(status, msg))
            }
        }
    }
}

impl Transport for WinHttpTransport {
    fn transcribe(&self, req: &SttRequest<'_>) -> Result<String, VoiceError> {
        let key = secrets::read_key().ok_or(VoiceError::NoKey)?;
        let body = build_stt_payload(req.model, req.wav);
        let resp = post_json("/api/v1/audio/transcriptions", key.as_str(), &body)?;
        let raw = resp["text"].as_str().unwrap_or_default();
        Ok(clean_transcript(raw))
    }

    fn ask(&self, req: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        let key = secrets::read_key().ok_or(VoiceError::NoKey)?;
        let body = build_ask_payload(req.model, req.prompt, req.web_search);
        let resp = post_json("/api/v1/chat/completions", key.as_str(), &body)?;
        Ok(parse_ask_response(&resp))
    }

    fn cleanup(&self, req: &CleanupRequest<'_>) -> Result<String, VoiceError> {
        if !cleanup::needs_llm_cleanup(req.style) {
            return Ok(cleanup::apply_local(req.raw, req.style));
        }
        let Some(key) = secrets::read_key() else {
            return Ok(cleanup::apply_local(req.raw, req.style));
        };
        let body = build_cleanup_payload(req.model, req.raw, req.style);
        let resp = post_json("/api/v1/chat/completions", key.as_str(), &body)?;
        let text = parse_ask_response(&resp).text;
        if text.is_empty() {
            Ok(cleanup::apply_local(req.raw, req.style))
        } else {
            Ok(text)
        }
    }
}

/// Optional pure-WinHTTP Deepgram transcription helper for live preview chunks
/// when a `deepgram.Sable` key is stored in Credential Manager.
pub fn deepgram_transcribe_wav(wav: &[u8]) -> Result<String, VoiceError> {
    let key = secrets::read_deepgram_key().ok_or(VoiceError::NoKey)?;
    unsafe {
        let mut raw_session = WinHttpOpen(
            w!("Sable/0.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if raw_session.is_null() {
            raw_session = WinHttpOpen(
                w!("Sable/0.1"),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if raw_session.is_null() {
            return Err(VoiceError::Network("WinHttpOpen failed".into()));
        }
        let session = HInternet(raw_session);
        let _ = WinHttpSetTimeouts(session.0, 3_000, 3_000, 8_000, 10_000);

        let host_w = HSTRING::from("api.deepgram.com");
        let raw_conn = WinHttpConnect(session.0, &host_w, PORT, 0);
        if raw_conn.is_null() {
            return Err(VoiceError::Network("WinHttpConnect failed".into()));
        }
        let conn = HInternet(raw_conn);

        let path_w = HSTRING::from("/v1/listen?model=nova-3&smart_format=true");
        let raw_req = WinHttpOpenRequest(
            conn.0,
            w!("POST"),
            &path_w,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if raw_req.is_null() {
            return Err(VoiceError::Network("WinHttpOpenRequest failed".into()));
        }
        let req = HInternet(raw_req);

        let mut headers = format!(
            "Content-Type: audio/wav\r\nAuthorization: Token {}\r\n",
            key.as_str()
        );
        let headers_w: Vec<u16> = headers.encode_utf16().collect();
        for b in headers.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
        drop(key);
        let add_res = WinHttpAddRequestHeaders(
            req.0,
            &headers_w,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );
        drop(headers_w);
        if add_res.is_err() {
            return Err(VoiceError::Network("Failed to set Deepgram headers".into()));
        }

        let len = wav.len() as u32;
        if WinHttpSendRequest(req.0, None, Some(wav.as_ptr().cast()), len, len, 0).is_err()
            || WinHttpReceiveResponse(req.0, std::ptr::null_mut()).is_err()
        {
            return Err(VoiceError::Network("Could not reach Deepgram".into()));
        }

        let mut status_code = 0u32;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status_code).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| VoiceError::Network("Could not read Deepgram status".into()))?;

        let mut resp_bytes = Vec::new();
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut avail).is_err() || avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(MAX_RESPONSE_BYTES.saturating_sub(resp_bytes.len()));
            if to_read == 0 {
                break;
            }
            let start = resp_bytes.len();
            resp_bytes.resize(start + to_read, 0);
            let mut read = 0u32;
            if WinHttpReadData(
                req.0,
                resp_bytes[start..].as_mut_ptr().cast(),
                to_read as u32,
                &mut read,
            )
            .is_err()
            {
                return Err(VoiceError::Network(
                    "Error reading Deepgram response".into(),
                ));
            }
            resp_bytes.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }

        let status = status_code as u16;
        if !(200..=299).contains(&status) {
            return Err(if status == 401 {
                VoiceError::Unauthorized
            } else {
                VoiceError::Api(status, "Deepgram preview request failed".into())
            });
        }
        let v: Value = serde_json::from_slice(&resp_bytes)
            .map_err(|e| VoiceError::Api(status, format!("Invalid Deepgram JSON: {e}")))?;
        let text = v["results"]["channels"][0]["alternatives"][0]["transcript"]
            .as_str()
            .unwrap_or_default();
        Ok(clean_transcript(text))
    }
}

/// Pure-Rust standard RFC 4648 Base64 encoder (zero third-party crate).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn openrouter_payloads_match_contract() {
        let stt = build_stt_payload(DEFAULT_STT_MODEL, b"RIFF");
        assert_eq!(stt["model"], DEFAULT_STT_MODEL);
        assert_eq!(stt["input_audio"]["format"], "wav");
        assert_eq!(stt["input_audio"]["data"], base64_encode(b"RIFF"));

        let ask_plain = build_ask_payload(DEFAULT_ASK_MODEL, "Hello", false);
        assert!(ask_plain.get("plugins").is_none());
        let ask_web = build_ask_payload(DEFAULT_ASK_MODEL, "Latest weather", true);
        assert_eq!(ask_web["plugins"][0]["id"], "web");

        for style in CleanupStyle::ALL {
            let p = build_cleanup_payload(DEFAULT_ASK_MODEL, "um hello", *style);
            assert_eq!(p["model"], DEFAULT_ASK_MODEL);
            assert_eq!(p["messages"][0]["role"], "system");
            assert_eq!(p["messages"][0]["content"], cleanup::cleanup_prompt(*style));
            assert_eq!(p["messages"][1]["content"], "um hello");
        }

        assert_eq!(clean_transcript("  hello   world \t  "), "hello world");
    }
}
