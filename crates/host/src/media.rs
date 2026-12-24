//! One WinRT listener for all displays. Read metadata and decode art away from
//! the shell thread, and release the old subscriptions on a session change.
use super::*;
use island::Player;
use std::sync::{mpsc, Arc};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::Imaging::*,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Info,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

pub const READY: u32 = WM_APP + 33;
#[derive(Clone, Copy)]
enum Request {
    Refresh(bool),
    Button(usize),
    Seek(f32),
    Stop,
}
#[derive(Default)]
pub struct Monitor {
    pub player: Player,
    requests: Option<mpsc::Sender<Request>>,
    updates: Option<mpsc::Receiver<Player>>,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request::Stop);
        }
    }
}
impl Monitor {
    pub fn start(&mut self) {
        let tid = unsafe { GetCurrentThreadId() };
        let (tx, rx) = mpsc::channel();
        let (out, updates) = mpsc::channel();
        self.requests = Some(tx.clone());
        self.updates = Some(updates);
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
                let _ = listen(tid, tx, rx, out);
                unsafe { RoUninitialize() }
            }
        });
    }
    pub fn seek(&self, fraction: f32) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request::Seek(fraction));
        }
    }
    /// What Windows would have said of the player, for `media_ready`.
    #[cfg(test)]
    pub fn tell(&mut self, player: Player) {
        let (tx, rx) = mpsc::channel();
        tx.send(player).unwrap();
        self.updates = Some(rx)
    }
}
impl App {
    pub fn media(&mut self, i: usize) {
        if !self.bar.writable {
            return;
        }
        if !self.media.player.title.is_empty() {
            if let Some(tx) = &self.media.requests {
                let _ = tx.send(Request::Button(i));
            }
        } else {
            use hardware::MediaKey::*;
            self.quick_action(hardware::Action::Media {
                key: match i {
                    0 => Prev,
                    2 => Next,
                    _ => PlayPause,
                },
            });
        }
    }
    pub fn media_ready(&mut self) {
        let Some(player) = self
            .media
            .updates
            .as_ref()
            .and_then(|rx| rx.try_iter().last())
        else {
            return;
        };
        let was = self.playing();
        if self.media.player.title != player.title
            || self.media.player.artist != player.artist
            || was != (player.rate > 0.)
        {
            self.ui.dirty = true;
        }
        // An app that plays says every few seconds how far it is. A resting
        // Notch shows the picture and that something plays, not how far.
        let picture = |p: &Player| p.art.as_ref().map(Arc::as_ptr);
        let shown = self.media.player.title != player.title
            || picture(&self.media.player) != picture(&player)
            || was != (player.rate > 0.);
        self.media.player = player;
        self.desk.stale(WidgetKind::Media);
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                island.set_player(self.media.player.clone());
                surface.dirty |= shown || island.state != State::Rest;
            }
        }
        if was != self.playing() && self.bar.pins.position(dock::MEDIA).is_some() {
            self.sync_icons(false);
        }
        self.renew_media_card(shown)
    }
    /// The Music card above a Dock follows what plays. Another track, or
    /// none, can take another height, so the card is then placed anew.
    fn renew_media_card(&mut self, anew: bool) {
        let kind = self.card.as_ref().map(|c| c.widget.kind);
        if kind != Some(WidgetKind::Media) {
            return;
        }
        let Some((s, id)) = self.items.shown.clone().filter(|_| anew) else {
            return self.renew_card();
        };
        if s < self.screens.len() {
            let _ = self.show_card(s, &id);
        }
    }
}
fn art(info: &Info) -> Option<Arc<Image>> {
    let stream = info.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    if stream.Size().ok()? > 8 * 1024 * 1024 {
        return None;
    }
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    if w == 0
        || h == 0
        || w.saturating_mul(h) > 32_000_000
        || w.max(h) > 16384
        || w.max(h) > w.min(h) * 16
    {
        return None;
    }
    let side = w.min(h);
    let t = BitmapTransform::new().ok()?;
    t.SetScaledWidth(w * 200 / side).ok()?;
    t.SetScaledHeight(h * 200 / side).ok()?;
    t.SetBounds(BitmapBounds {
        X: (w * 200 / side - 200) / 2,
        Y: (h * 200 / side - 200) / 2,
        Width: 200,
        Height: 200,
    })
    .ok()?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()?;
    let pixels = data.DetachPixelData().ok()?.to_vec();
    (pixels.len() == 200 * 200 * 4).then(|| {
        Arc::new(Image {
            pixels,
            width: 200,
            height: 200,
        })
    })
}
fn read(session: &Session, old: &Player, reload: bool) -> Result<Player> {
    let state = session.GetPlaybackInfo()?;
    let status = state.PlaybackStatus()?;
    if !matches!(status, Status::Playing | Status::Paused) {
        return Ok(Player::default());
    }
    let mut p = if reload || old.title.is_empty() {
        let info = session.TryGetMediaPropertiesAsync()?.join()?;
        let title = info.Title()?.to_string();
        if title.trim().is_empty() {
            return Ok(Player::default());
        }
        let artist = info.Artist().unwrap_or_default().to_string();
        Player {
            title,
            artist: if artist.is_empty() {
                info.Subtitle().unwrap_or_default().to_string()
            } else {
                artist
            },
            art: art(&info),
            ..Default::default()
        }
    } else {
        old.clone()
    };
    p.rate = if status == Status::Playing {
        state
            .PlaybackRate()
            .and_then(|r| r.Value())
            .unwrap_or(1.)
            .clamp(0.1, 16.) as f32
    } else {
        0.
    };
    let controls = state.Controls()?;
    p.buttons = [
        controls.IsPreviousEnabled()?,
        controls.IsPlayPauseToggleEnabled()?
            || if p.rate > 0. {
                controls.IsPauseEnabled()?
            } else {
                controls.IsPlayEnabled()?
            },
        controls.IsNextEnabled()?,
    ];
    p.duration = 0.;
    p.seek = false;
    if let Ok(t) = session.GetTimelineProperties() {
        let start = t.StartTime()?.Duration;
        let span = t.EndTime()?.Duration.saturating_sub(start);
        if (1..=10_000_000 * 86400 * 30i64).contains(&span) {
            p.duration = span as f32 / 1e7;
            p.position = t.Position()?.Duration.saturating_sub(start).clamp(0, span) as f32 / 1e7;
            if let Ok(stamp) = t.LastUpdatedTime() {
                let unix = stamp.UniversalTime.saturating_sub(116444736000000000) as f64 / 1e7;
                let elapsed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs_f64()
                    - unix;
                if (0.0..p.duration as f64).contains(&elapsed) {
                    p.position += elapsed as f32 * p.rate;
                }
            }
            p.seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
            p.at = Some(std::time::Instant::now());
        }
    }
    Ok(p)
}
fn command(session: &Session, req: Request, player: &Player) -> Result<()> {
    let action = match req {
        Request::Button(i) if player.buttons.get(i) == Some(&true) => match i {
            0 => session.TrySkipPreviousAsync()?,
            2 => session.TrySkipNextAsync()?,
            _ if session
                .GetPlaybackInfo()?
                .Controls()?
                .IsPlayPauseToggleEnabled()? =>
            {
                session.TryTogglePlayPauseAsync()?
            }
            _ if player.rate > 0. => session.TryPauseAsync()?,
            _ => session.TryPlayAsync()?,
        },
        Request::Seek(f) if player.seek => {
            let t = session.GetTimelineProperties()?;
            let start = t.StartTime()?.Duration;
            let pos = start.saturating_add((player.duration * 1e7 * f.clamp(0., 1.)) as i64);
            session.TryChangePlaybackPositionAsync(pos.min(t.EndTime()?.Duration))?
        }
        _ => return Ok(()),
    };
    action.join()?;
    Ok(())
}
fn listen(
    tid: u32,
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Request>,
    out: mpsc::Sender<Player>,
) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    macro_rules! changed {
        ($metadata:expr) => {{
            let notify = tx.clone();
            TypedEventHandler::new(move |_, _| {
                let _ = notify.send(Request::Refresh($metadata));
                Ok(())
            })
        }};
    }
    let token = manager.CurrentSessionChanged(&changed!(true))?;
    let mut current: Option<Session> = None;
    let mut events = (None, None, None);
    let mut player = Player::default();
    let _ = tx.send(Request::Refresh(true));
    while let Ok(req) = rx.recv() {
        let next = manager.GetCurrentSession().ok();
        let switched = next != current;
        if switched || matches!(req, Request::Stop) {
            if let Some(s) = current.take() {
                if let Some(k) = events.0 {
                    let _ = s.RemovePlaybackInfoChanged(k);
                }
                if let Some(k) = events.1 {
                    let _ = s.RemoveTimelinePropertiesChanged(k);
                }
                if let Some(k) = events.2 {
                    let _ = s.RemoveMediaPropertiesChanged(k);
                }
            }
            if matches!(req, Request::Stop) {
                break;
            }
            current = next;
            if let Some(s) = &current {
                events = (
                    s.PlaybackInfoChanged(&changed!(false)).ok(),
                    s.TimelinePropertiesChanged(&changed!(false)).ok(),
                    s.MediaPropertiesChanged(&changed!(true)).ok(),
                );
            }
        }
        player = if let Some(s) = &current {
            if !switched {
                let _ = command(s, req, &player);
            }
            read(
                s,
                &player,
                switched || matches!(req, Request::Refresh(true)),
            )
            .unwrap_or_default()
        } else {
            Player::default()
        };
        if out.send(player.clone()).is_err() {
            break;
        }
        unsafe {
            let _ = PostThreadMessageW(tid, READY, WPARAM(0), LPARAM(0));
        }
    }
    manager.RemoveCurrentSessionChanged(token)
}

#[test]
#[ignore = "Requires the Windows media broker"]
fn reads_system_session_without_transport_actions() {
    let mut monitor = Monitor::default();
    monitor.start();
    let p = monitor
        .updates
        .as_ref()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("No response from the Windows media broker");
    if p.title.is_empty() {
        assert_eq!(p.rate, 0.);
        assert_eq!(p.buttons, [false; 3]);
        assert!(!p.seek && p.art.is_none());
    } else {
        assert!(p.rate.is_finite());
        assert!(!p.seek || p.duration > 0.);
    }
    println!(
        "Windows media broker responded, active item: {}",
        !p.title.is_empty()
    );
}
