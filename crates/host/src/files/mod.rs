//! `sable.exe --files`: every window of Sable Files, in one process of their
//! own. A fault here ends no Dock and no Notch, and no file is changed here.
//!
//! One thread owns the windows and draws them. It asks nothing of the file
//! system or the shell, ever: whatever may wait is asked by a worker, which
//! leaves its answer in the inbox and rings [`frame::NEWS`].
use super::*;
use render::chain::{Card, Composer, Engine, Screen};
use std::{cell::RefCell, sync::mpsc};

pub mod ask;
mod frame;
#[cfg(test)]
mod stage;
#[cfg(test)]
mod tests;
use frame::Event;

/// How big a window is the first time, in units.
const SIZE: (f32, f32) = (1180., 760.);

/// What a worker leaves in the inbox.
enum News {
    /// The graphics card is ready to take over from the processor.
    Card(Result<Card>),
}
/// How a worker reaches the windows.
#[derive(Clone)]
struct Post {
    inbox: mpsc::Sender<News>,
    hub: isize,
}
impl Post {
    fn send(&self, news: News) {
        if self.inbox.send(news).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hub as _)), frame::NEWS, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// One window.
struct Win {
    hwnd: HWND,
    screen: Screen,
    scale: f32,
    dirty: bool,
}
/// Every window of the process.
struct Manager {
    renderer: Renderer,
    engine: Engine,
    composer: Composer,
    windows: Vec<Win>,
    /// A device that waits for a quiet moment to take over.
    card: Option<Card>,
    post: Post,
    news: mpsc::Receiver<News>,
    palette: Palette,
    /// When something was last pressed, moved or scrolled.
    touched: f64,
}
thread_local! {
    static MANAGER: RefCell<Option<Manager>> = const { RefCell::new(None) };
}
/// Take up what Windows said, unless that is being done already.
fn take_up() {
    MANAGER.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else {
            return;
        };
        let Some(m) = m.as_mut() else { return };
        while let Some((hwnd, event)) = frame::next() {
            if let Err(e) = m.event(hwnd, event) {
                eprintln!("Files: {e}")
            }
        }
    })
}
impl Manager {
    fn new() -> Result<Self> {
        // The device of the first picture is made while the rest is read.
        let card = std::thread::spawn(|| Card::new(true));
        let renderer = Renderer::new()?;
        let hub = frame::hub()?;
        let (inbox, news) = mpsc::channel();
        let card = card
            .join()
            .map_err(|_| windows::core::Error::from(E_FAIL))??;
        let prefs = Preferences::default();
        Ok(Self {
            engine: Engine::new(&renderer, card)?,
            renderer,
            composer: Composer::new()?,
            windows: vec![],
            card: None,
            post: Post {
                inbox,
                hub: hub.0 as isize,
            },
            news,
            palette: Palette::for_preferences(
                prefs.look(SurfaceId::Search),
                false,
                &prefs,
                prefs.accent.ramp().live,
            ),
            touched: 0.,
        })
    }
    fn open(&mut self) -> Result<HWND> {
        let hwnd = frame::window(SIZE, self.windows.last().map(|w| w.hwnd))?;
        let scale = frame::scale(hwnd);
        self.windows.push(Win {
            screen: Screen::new(&self.composer, &self.engine, hwnd, frame::size(hwnd), scale)?,
            hwnd,
            scale,
            dirty: true,
        });
        self.draw(hwnd)?;
        Ok(hwnd)
    }
    /// Have the graphics card made ready behind the first picture.
    fn call_card(&self) {
        let post = self.post.clone();
        std::thread::spawn(move || post.send(News::Card(Card::new(false))));
    }
    fn draw(&mut self, hwnd: HWND) -> Result<()> {
        let Some(w) = self.windows.iter_mut().find(|w| w.hwnd == hwnd) else {
            return Ok(());
        };
        w.dirty = false;
        let (size, p) = (frame::size(hwnd), self.palette);
        w.scale = frame::scale(hwnd);
        let tools = (&self.renderer, &self.engine, &self.composer);
        w.screen
            .frame(tools, size, w.scale, |c| sheet(c, size, w.scale, p))
    }
    /// Let the graphics card take over, once nobody is doing anything.
    fn hand_over(&mut self) -> Result<()> {
        let Some(card) = self.card.take() else {
            return Ok(());
        };
        let engine = Engine::new(&self.renderer, card)?;
        for w in &mut self.windows {
            let (size, scale, p) = (w.screen.size(), w.scale, self.palette);
            let tools = (&self.renderer, &engine, &self.composer);
            w.screen.hand_over(tools, |c| sheet(c, size, scale, p))?
        }
        self.engine = engine;
        Ok(())
    }
    fn event(&mut self, hwnd: HWND, event: Event) -> Result<()> {
        match event {
            Event::News => {
                while let Ok(news) = self.news.try_recv() {
                    match news {
                        News::Card(card) => self.card = card.ok(),
                    }
                }
            }
            Event::Size | Event::Paint | Event::Look => self.draw(hwnd)?,
            Event::Scale(r) => unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )?;
                self.draw(hwnd)?
            },
            Event::Released(Some(what)) => frame::command(hwnd, what),
            Event::Close => {
                self.windows.retain(|w| w.hwnd != hwnd);
                unsafe { DestroyWindow(hwnd)? };
                if self.windows.is_empty() {
                    unsafe { PostQuitMessage(0) }
                }
            }
            _ => self.touched = now(),
        }
        Ok(())
    }
}
/// Stands in for the window's own drawing until that is there.
fn sheet(c: &Canvas, size: (u32, u32), scale: f32, p: Palette) {
    let (w, h) = (size.0 as f32 / scale, size.1 as f32 / scale);
    c.linear(
        0.,
        0.,
        w,
        h,
        0.,
        false,
        &[(0., p.raised, p.alpha), (1., p.base, p.alpha)],
    );
    for i in 0..((h - 76.) / 28.) as usize {
        let y = 76. + i as f32 * 28.;
        c.glyph(Glyph::Folder, 16., y + 6., 16., LIGHT);
        c.text(
            &format!("A folder with a name, number {i}"),
            40.,
            y + 18.,
            w - 56.,
            13.,
            0,
            WHITE,
        )
    }
}
/// The role: until the last window is closed.
pub fn role() -> AnyResult<()> {
    let mut manager = Manager::new()?;
    let hwnd = manager.open()?;
    manager.call_card();
    MANAGER.set(Some(manager));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(MANAGER.take());
    Ok(())
}
