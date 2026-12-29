//! The WebView2 navigation path is slow for a megabyte of inline HTML.
//! Navigate only a small, local loader. Its one string comes from the
//! executable. The regular IPC channel carries JSON objects, never markup.
use std::cell::Cell;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::UI::WindowsAndMessaging::PostQuitMessage,
};

pub const LOADER: PCWSTR = w!(
    r#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: https://sable-captures.invalid; font-src data:; media-src https://sable-captures.invalid"><script>
const port = window.chrome.webview;
function install(event) {
    if (typeof event.data !== "string") return;
    port.removeEventListener("message", install);
    document.open();
    document.write(event.data);
    document.close();
}
port.addEventListener("message", install);
port.postMessage("sable-document");
</script>"#
);

pub struct Document(Cell<Option<HSTRING>>);

impl Document {
    pub fn new(bundle: HSTRING) -> Self {
        Self(Cell::new(Some(bundle)))
    }

    fn take(&self, request: &str) -> Option<HSTRING> {
        if request == r#""sable-document""# {
            self.0.take()
        } else {
            None
        }
    }

    /// Called on the host's STA. Release the bundle as soon as WebView2
    /// takes its copy. Do not leave a hidden child if the send fails.
    pub fn deliver(&self, request: &str, from: Option<&ICoreWebView2>) -> bool {
        let Some(bundle) = self.take(request) else {
            return false;
        };
        unsafe {
            if from.is_none_or(|view| view.PostWebMessageAsString(&bundle).is_err()) {
                eprintln!("WebView2 could not load the embedded page");
                PostQuitMessage(1);
            }
        }
        true
    }
}

#[test]
fn only_the_loader_can_request_the_fixed_bundle_once() {
    let page = Document::new(HSTRING::from("compiled bundle"));
    assert!(page.take(r#"{"cmd":"hydrate"}"#).is_none());
    assert!(page
        .take(r#"{"cmd":"sable-document","html":"other"}"#)
        .is_none());
    assert_eq!(page.take(r#""sable-document""#).unwrap(), "compiled bundle");
    assert!(page.take(r#""sable-document""#).is_none());
}
