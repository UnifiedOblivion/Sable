//! Exercise the Windows browser's actual media pipeline on a message-only
//! controller. A seek decodes a frame without playing any sound or using a
//! real user's history, clipboard or WebView profile.
use super::*;
use crate::files_window::stage::Scratch;
use windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE;

#[test]
#[ignore = "requires the installed WebView2 runtime and H.264 codec"]
fn embedded_recording_has_a_seekable_frame() {
    let _com = crate::events::Apartment::enter();
    let data = Scratch::new("media-webview");
    let folder = HSTRING::from(data.0.as_os_str());
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/media/sable-v08-tour.mp4")
        .canonicalize()
        .unwrap();
    let source = data.0.join("sample.mp4");
    std::fs::copy(sample, &source).unwrap();
    unsafe {
        let (send, receive) = mpsc::channel();
        let ready =
            wv::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let _ = send.send(hr.map(|()| env));
                Ok(())
            }));
        let options: ICoreWebView2EnvironmentOptions =
            wv::CoreWebView2EnvironmentOptions::default().into();
        options.SetAdditionalBrowserArguments(w!("--mute-audio --disable-background-networking --disable-component-update --disable-sync --disable-extensions --disable-gpu --disable-software-rasterizer --in-process-gpu --disk-cache-size=1 --media-cache-size=1")).unwrap();
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, &options, &ready)
            .unwrap();
        let env = wv::wait_with_pump(receive).unwrap().unwrap().unwrap();
        let (send, receive) = mpsc::channel();
        let made =
            wv::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, ctl| {
                let _ = send.send(hr.map(|()| ctl));
                Ok(())
            }));
        env.CreateCoreWebView2Controller(HWND_MESSAGE, &made)
            .unwrap();
        let ctl = Controller(wv::wait_with_pump(receive).unwrap().unwrap().unwrap());
        let core = ctl.0.CoreWebView2().unwrap();
        let player = playback::install(&core, &env).unwrap();
        let src = player.grant("73", playback::open("73", source)).unwrap();
        let page = r#"<!doctype html><video muted preload="auto"></video><script>
const v = document.querySelector('video');
const report = status => chrome.webview.postMessage({status, width:v.videoWidth, seconds:v.currentTime, duration:v.duration});
setTimeout(() => report('timeout'), 12000);
v.onerror = () => report(v.error.message);
v.onloadedmetadata = () => { v.currentTime = v.duration / 2 };
v.onseeked = () => report('seeked');
v.src = 'CLIP';
</script>"#.replace("CLIP",&src);
        let load = |page: String| -> Value {
            let document = crate::embedded::Document::new(HSTRING::from(page));
            let (send, receive) = mpsc::channel();
            let mut token = 0;
            core.add_WebMessageReceived(
                &wv::WebMessageReceivedEventHandler::create(Box::new(move |from, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        args.WebMessageAsJson(&mut raw)?;
                        let line = wv::take_pwstr(raw);
                        if !document.deliver(&line, from.as_ref()) {
                            let _ = send.send(line);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
            .unwrap();
            core.NavigateToString(crate::embedded::LOADER).unwrap();
            let reply = wv::wait_with_pump(receive).unwrap();
            core.remove_WebMessageReceived(token).unwrap();
            eprintln!("{reply}");
            serde_json::from_str(&reply).unwrap()
        };
        let result = load(page);
        player.clear();
        assert_eq!(result["status"], "seeked", "{result}");
        assert!(result["width"].as_u64().unwrap() > 0);
        let at = result["seconds"].as_f64().unwrap();
        assert!(at > 0. && (at - result["duration"].as_f64().unwrap() / 2.).abs() < 0.1);

        let png = data.0.join("detail.png");
        let original = render::Image {
            width: 3840,
            height: 32,
            pixels: vec![255; 3840 * 32 * 4],
        };
        std::fs::write(&png, render::encode_png(&original).unwrap()).unwrap();
        let src = player
            .grant("74", playback::detail("74", png.clone()))
            .unwrap();
        let page = r#"<!doctype html><script>
const shot = new Image();
const report = status => chrome.webview.postMessage({status, width:shot.naturalWidth});
setTimeout(() => report('timeout'), 12000);
shot.src = 'SHOT';
shot.decode().then(() => report('decoded'), () => report('error'));
</script>"#
            .replace("SHOT", &src);
        let result = load(page);
        player.clear();
        assert_eq!(result, json!({"status":"decoded","width":3840}));
        std::fs::remove_file(png).unwrap();
    }
    // WebView2 releases the temporary profile asynchronously.
    for _ in 0..50 {
        if std::fs::remove_dir_all(&data.0).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
