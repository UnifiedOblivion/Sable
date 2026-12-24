//! Dragging, out of a window of ours and into one.
//!
//! The picture and the words beside the pointer are Windows' own, so they go
//! on over every other program. Whoever is dragged over says in them what a
//! drop would do.
use super::*;
use std::cell::OnceCell;
use windows::{
    core::GUID,
    Win32::{
        Graphics::Gdi::*,
        System::SystemServices::{MK_CONTROL, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS},
    },
};

/// The keys and the button somebody drags with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The right button, with which one is asked what to do.
    pub right: bool,
}
impl Held {
    fn of(keys: MODIFIERKEYS_FLAGS) -> Self {
        let has = |k: u32| keys.0 & k != 0;
        Self {
            ctrl: has(MK_CONTROL.0),
            shift: has(MK_SHIFT.0),
            // MK_ALT, which Windows has in another file.
            alt: has(0x20),
            right: has(MK_RBUTTON.0),
        }
    }
}
/// Where the pointer is, on the displays, and what is held with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    pub at: (i32, i32),
    pub held: Held,
    /// What whoever drags it lets others do: [`COPY`], [`MOVE`], [`LINK`].
    pub may: u32,
}
/// A window over which something is dragged. All of it is called on the
/// thread of the window, while the other program waits.
pub trait Lands {
    /// It has come over the window.
    fn comes(&self, offer: &Offer, hand: Hand) -> u32;
    /// It goes on over it. Returns what a drop would do here.
    fn goes_on(&self, offer: &Offer, hand: Hand) -> u32;
    /// It went on elsewhere, or was given up.
    fn leaves(&self);
    /// It is let go. Returns what has become of it.
    fn lands(&self, offer: &Offer, hand: Hand) -> u32;
}

/// Another program has to reach it on the thread of the window, and Windows
/// sees to that only for one that says so.
#[implement(IDropTarget, Agile = false)]
struct Target {
    hwnd: HWND,
    lands: Box<dyn Lands>,
    over: RefCell<Option<Offer>>,
    /// Draws the picture of what is dragged while it is over this window.
    helper: OnceCell<Option<IDropTargetHelper>>,
}
impl Target {
    fn helper(&self) -> Option<&IDropTargetHelper> {
        let made =
            || unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
        self.helper.get_or_init(made).as_ref()
    }
}
fn hand(keys: MODIFIERKEYS_FLAGS, at: &POINTL, may: *mut DROPEFFECT) -> Hand {
    Hand {
        at: (at.x, at.y),
        held: Held::of(keys),
        may: unsafe { may.as_ref() }.map_or(NONE, |e| e.0),
    }
}
fn answer(to: *mut DROPEFFECT, effect: u32) -> DROPEFFECT {
    if let Some(to) = unsafe { to.as_mut() } {
        *to = DROPEFFECT(effect)
    }
    DROPEFFECT(effect)
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: windows::core::Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        let offer = Offer::of(data);
        self.over.replace(Some(offer.clone()));
        let said = answer(effect, self.lands.comes(&offer, hand(keys, at, effect)));
        if let Some(helper) = self.helper() {
            let at = POINT { x: at.x, y: at.y };
            unsafe {
                let _ = helper.DragEnter(self.hwnd, data, &at, said);
            }
        }
        Ok(())
    }
    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let over = self.over.borrow().clone();
        let goes = |offer: &Offer| self.lands.goes_on(offer, hand(keys, at, effect));
        let said = answer(effect, over.as_ref().map_or(NONE, goes));
        if let Some(helper) = self.helper() {
            let at = POINT { x: at.x, y: at.y };
            unsafe {
                let _ = helper.DragOver(&at, said);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = self.helper() {
            unsafe {
                let _ = helper.DragLeave();
            }
        }
        if let Some(offer) = self.over.take() {
            offer.describe(&Words::default())
        }
        self.lands.leaves();
        Ok(())
    }
    fn Drop(
        &self,
        data: windows::core::Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        self.over.take();
        if let Some(helper) = self.helper() {
            let at = POINT { x: at.x, y: at.y };
            unsafe {
                // The picture goes now, however long the rest may take.
                let _ = helper.Drop(data, &at, DROPEFFECT(NONE));
            }
        }
        let offer = Offer::of(data);
        answer(effect, self.lands.lands(&offer, hand(keys, at, effect)));
        Ok(())
    }
}
/// A window takes what is dragged over it, for as long as this lives. It has
/// to go before the window does.
pub struct Door {
    hwnd: HWND,
    pub target: IDropTarget,
}
impl Door {
    /// The thread of the window has to have begun [`Ole`].
    pub fn open(hwnd: HWND, lands: impl Lands + 'static) -> Result<Self> {
        let target: IDropTarget = Target {
            hwnd,
            lands: Box::new(lands),
            over: RefCell::default(),
            helper: OnceCell::new(),
        }
        .into();
        unsafe { RegisterDragDrop(hwnd, &target)? };
        Ok(Self { hwnd, target })
    }
}
impl Drop for Door {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}

/// The mark in the words beside the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    /// No words, and the mark that goes with what a drop would do.
    #[default]
    Plain,
    No,
    Move,
    Copy,
    Link,
}
/// The words beside the pointer: `text`, where `%1` stands for `name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    pub mark: Mark,
    pub text: String,
    pub name: String,
}
impl Offer {
    /// Have these words stand beside the pointer, where whoever drags it has
    /// room for some.
    pub fn describe(&self, words: &Words) {
        /// The room for each of the two, and the last one stays nought.
        const ROOM: usize = 260;
        let mark = match words.mark {
            Mark::Plain => DROPIMAGE_INVALID,
            Mark::No => DROPIMAGE_NONE,
            Mark::Move => DROPIMAGE_MOVE,
            Mark::Copy => DROPIMAGE_COPY,
            Mark::Link => DROPIMAGE_LINK,
        };
        // DROPDESCRIPTION: the mark, and then both texts.
        let mut bytes = mark.0.to_le_bytes().to_vec();
        for text in [&words.text, &words.name] {
            let mut units: Vec<u16> = text.encode_utf16().take(ROOM - 1).collect();
            units.resize(ROOM, 0);
            bytes.extend(units.iter().flat_map(|u| u.to_le_bytes()))
        }
        debug_assert_eq!(bytes.len(), size_of::<DROPDESCRIPTION>());
        self.put(formats().description, &bytes)
    }
    /// Whoever drags it shows such words.
    pub fn is_labelled(&self) -> bool {
        self.number(formats().showing_text).is_some_and(|n| n != 0)
    }
    /// The program wants its files read while it goes on with other things.
    /// It keeps them until [`Offer::is_read`]. That has to come, or it keeps
    /// them for good.
    pub fn may_be_read_later(&self) -> bool {
        unsafe {
            let Ok(later) = self.0.cast::<IDataObjectAsyncCapability>() else {
                return false;
            };
            later.GetAsyncMode().is_ok_and(|on| on.as_bool()) && later.StartOperation(None).is_ok()
        }
    }
    /// All of it is here, or will not come. The program may remove what it
    /// had. For one that said yes to [`Offer::may_be_read_later`].
    pub fn is_read(&self, well: bool, effect: u32) {
        unsafe {
            if let Ok(later) = self.0.cast::<IDataObjectAsyncCapability>() {
                let how = if well { S_OK } else { E_FAIL };
                let _ = later.EndOperation(how, None, effect);
            }
        }
    }
    /// The same for another thread, or for later.
    pub fn send(&self) -> Result<Sent> {
        let table = table()?;
        let cookie = unsafe { table.RegisterInterfaceInGlobal(&self.0, &IDataObject::IID)? };
        Ok(Sent(cookie))
    }
}
/// Where objects lie that several threads want.
fn table() -> Result<IGlobalInterfaceTable> {
    const TABLE: GUID = GUID::from_u128(0x00000323_0000_0000_c000_000000000046);
    unsafe { CoCreateInstance(&TABLE, None, CLSCTX_INPROC_SERVER) }
}
/// What a program offers, on its way to another thread.
pub struct Sent(u32);
impl Sent {
    /// The calling thread has to be in an apartment.
    pub fn offer(&self) -> Result<Offer> {
        let mut data = std::ptr::null_mut();
        unsafe {
            table()?.GetInterfaceFromGlobal(self.0, &IDataObject::IID, &mut data)?;
            Ok(Offer(IDataObject::from_raw(data)))
        }
    }
}
impl Drop for Sent {
    fn drop(&mut self) {
        if let Ok(table) = table() {
            unsafe {
                let _ = table.RevokeInterfaceFromGlobal(self.0);
            }
        }
    }
}

// --- out of a window ------------------------------------------------------

/// The picture that goes with the pointer: its size and its pixels as blue,
/// green, red and how much of each, with the last one worked in, and where
/// the pointer holds it.
pub fn picture(object: &IDataObject, size: (u32, u32), pixels: &[u8], grip: (i32, i32)) {
    let _ = show_picture(object, size, pixels, grip);
}
fn show_picture(
    object: &IDataObject,
    (w, h): (u32, u32),
    pixels: &[u8],
    grip: (i32, i32),
) -> Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    if pixels.len() != w as usize * h as usize * 4 || pixels.is_empty() {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        let helper: IDragSourceHelper2 =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        // Before the picture, or there is no room for words.
        helper.SetFlags(DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32)?;
        let mut bits = std::ptr::null_mut();
        let page = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
        let _ = GdiFlush();
        let image = SHDRAGIMAGE {
            sizeDragImage: SIZE {
                cx: w as i32,
                cy: h as i32,
            },
            ptOffset: POINT {
                x: grip.0,
                y: grip.1,
            },
            hbmpDragImage: page,
            // No colour is left out.
            crColorKey: COLORREF(u32::MAX),
        };
        // It has the picture from here on, unless it says no.
        helper
            .InitializeFromBitmap(&image, object)
            .inspect_err(|_| {
                let _ = DeleteObject(page.into());
            })
    }
}
/// Drag something until it is let go or given up. Windows has the thread for
/// all that time, and hands on what others say to its windows. Returns what
/// whoever took it says it has done, and [`NONE`] where nobody took it.
pub fn drag(hwnd: HWND, object: &IDataObject, may: u32) -> u32 {
    unsafe { SHDoDragDrop(Some(hwnd), object, None, DROPEFFECT(may)) }.map_or(NONE, |e| e.0)
}
