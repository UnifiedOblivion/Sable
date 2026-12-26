//! Files on their way between programs, by the clipboard or by a drag. Both
//! ways: what we give away, and what another program offers.
//!
//! Nothing here changes a file, asks the shell or looks at a disk. A program
//! that offers something may take as long as it likes to answer, so an
//! [`Offer`] is read where somebody can wait.
use super::*;
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    mem::ManuallyDrop,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    sync::OnceLock,
};
use windows::{
    core::{implement, w, Interface, BOOL, HRESULT},
    Win32::{
        System::{
            Com::{StructuredStorage::*, *},
            DataExchange::*,
            Memory::*,
            Ole::*,
        },
        UI::Shell::*,
    },
};

mod drag;
pub use drag::*;

/// What a program may do with what it is given, or has done with it.
pub const NONE: u32 = DROPEFFECT_NONE.0;
pub const COPY: u32 = DROPEFFECT_COPY.0;
pub const MOVE: u32 = DROPEFFECT_MOVE.0;
pub const LINK: u32 = DROPEFFECT_LINK.0;

/// The numbers of the formats that have a name.
struct Formats {
    /// What whoever put it there wants done with it.
    preferred: u16,
    performed: u16,
    logical: u16,
    succeeded: u16,
    group: u16,
    group_plain: u16,
    contents: u16,
    zone: u16,
    png: u16,
    address: u16,
    /// The words beside the pointer of a drag, and whether some are shown.
    description: u16,
    showing_text: u16,
}
fn formats() -> &'static Formats {
    static ALL: OnceLock<Formats> = OnceLock::new();
    ALL.get_or_init(|| {
        let of = |name| unsafe { RegisterClipboardFormatW(name) as u16 };
        Formats {
            preferred: of(w!("Preferred DropEffect")),
            performed: of(w!("Performed DropEffect")),
            logical: of(w!("Logical Performed DropEffect")),
            succeeded: of(w!("Paste Succeeded")),
            group: of(w!("FileGroupDescriptorW")),
            group_plain: of(w!("FileGroupDescriptor")),
            contents: of(w!("FileContents")),
            zone: of(w!("ZoneIdentifier")),
            png: of(w!("PNG")),
            address: of(w!("UniformResourceLocatorW")),
            description: of(w!("DropDescription")),
            showing_text: of(w!("IsShowingText")),
        }
    })
}
fn format(kind: u16, part: i32, tymed: i32) -> FORMATETC {
    FORMATETC {
        cfFormat: kind,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: part,
        tymed: tymed as u32,
    }
}
/// A piece of memory with these bytes, as other programs take it.
fn memory(bytes: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
        let to = GlobalLock(h);
        if to.is_null() {
            let e = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast(), bytes.len());
        let _ = GlobalUnlock(h);
        Ok(h)
    }
}
fn bytes_of(h: HGLOBAL) -> Vec<u8> {
    unsafe {
        let (n, from) = (GlobalSize(h), GlobalLock(h).cast::<u8>());
        if from.is_null() {
            return vec![];
        }
        let bytes = std::slice::from_raw_parts(from, n).to_vec();
        let _ = GlobalUnlock(h);
        bytes
    }
}
fn medium_of(bytes: &[u8]) -> Result<STGMEDIUM> {
    Ok(STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 {
            hGlobal: memory(bytes)?,
        },
        pUnkForRelease: ManuallyDrop::new(None),
    })
}
/// The list of files Explorer puts on the clipboard, unit for unit: a name
/// need not be text.
pub fn list_of(paths: &[PathBuf]) -> Vec<u8> {
    // DROPFILES: where the names start, a point, and that they are wide.
    let mut bytes = Vec::with_capacity(24 + paths.len() * 160);
    for v in [20u32, 0, 0, 0, 1] {
        bytes.extend_from_slice(&v.to_le_bytes())
    }
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            bytes.extend_from_slice(&unit.to_le_bytes())
        }
    }
    bytes.extend_from_slice(&[0, 0]);
    bytes
}
/// The files in such a list. None at all where one of them is no full path:
/// whoever hears that its files were taken may remove every one it has named.
pub fn files_in(bytes: &[u8]) -> Vec<PathBuf> {
    let all = names_in(bytes);
    if all.iter().all(|p| p.is_absolute()) {
        all
    } else {
        vec![]
    }
}
/// All that such a list names, whatever that is.
fn names_in(bytes: &[u8]) -> Vec<PathBuf> {
    let at = |i: usize| {
        let four = bytes.get(i..i + 4)?;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    };
    let (Some(from), Some(wide)) = (at(0), at(16)) else {
        return vec![];
    };
    let names = bytes.get(from as usize..).unwrap_or_default();
    let units: Vec<u16> = if wide != 0 {
        let pairs = names.as_chunks::<2>().0;
        pairs.iter().map(|b| u16::from_le_bytes(*b)).collect()
    } else {
        // Two noughts in a row end the list.
        let end = names.windows(2).position(|w| w == [0, 0]);
        widened(&names[..end.map_or(names.len(), |e| e + 1)])
    };
    let mut all = vec![];
    for name in units.split(|u| *u == 0) {
        // The list ends with an empty name.
        if name.is_empty() {
            break;
        }
        all.push(PathBuf::from(OsString::from_wide(name)))
    }
    all
}
/// Letters of an old program, in the page of letters this PC has.
fn widened(bytes: &[u8]) -> Vec<u16> {
    use windows::Win32::Globalization::*;
    if bytes.is_empty() {
        return vec![];
    }
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        let mut out = vec![0; n.max(0) as usize];
        MultiByteToWideChar(
            CP_ACP,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            bytes,
            Some(&mut out),
        );
        out
    }
}

// --- what we give away ---------------------------------------------------

/// What another program says it has done with what we gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// With a drop, or before the last word on a paste.
    Performed(u32),
    /// Files that were cut are pasted.
    Pasted(u32),
    /// Whoever took a drop, and went on reading after that, is done. [`NONE`]
    /// where it did not go well.
    Read(u32),
}
enum Kept {
    Bytes(Vec<u8>),
    Stream(IStream),
}
/// Our own files as another program gets them. It lives on the thread that
/// made it, and answers there: without the last word Windows would call it on
/// any.
#[implement(IDataObject, IDataObjectAsyncCapability, Agile = false)]
struct Given {
    list: Vec<u8>,
    /// None for a drag: there the keys say it.
    wants: Option<u32>,
    /// What others have added: the picture of a drag, and what they did.
    more: RefCell<Vec<(FORMATETC, Kept)>>,
    /// Somebody has taken it and goes on reading.
    reads: Cell<bool>,
    said: Box<dyn Fn(Said)>,
}
/// Files to give away. `list` is from [`list_of`], and `wants` says what is
/// meant to be done with them: [`MOVE`] for files that were cut. None for
/// files that are dragged. Whoever takes those may go on reading after that.
pub fn give(list: Vec<u8>, wants: Option<u32>, said: impl Fn(Said) + 'static) -> IDataObject {
    Given {
        list,
        wants,
        more: RefCell::default(),
        reads: Cell::new(false),
        said: Box::new(said),
    }
    .into()
}
#[allow(non_snake_case)]
impl IDataObjectAsyncCapability_Impl for Given_Impl {
    fn SetAsyncMode(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn GetAsyncMode(&self) -> Result<BOOL> {
        Ok(self.wants.is_none().into())
    }
    fn StartOperation(&self, _: windows::core::Ref<IBindCtx>) -> Result<()> {
        self.reads.set(true);
        Ok(())
    }
    fn InOperation(&self) -> Result<BOOL> {
        Ok(self.reads.get().into())
    }
    fn EndOperation(
        &self,
        how: HRESULT,
        _: windows::core::Ref<IBindCtx>,
        effect: u32,
    ) -> Result<()> {
        if self.reads.replace(false) {
            (self.said)(Said::Read(if how.is_ok() { effect } else { NONE }))
        }
        Ok(())
    }
}
/// Somebody has taken what was dragged, and still reads it.
pub fn is_being_read(object: &IDataObject) -> bool {
    let later = object.cast::<IDataObjectAsyncCapability>();
    later.is_ok_and(|l| unsafe { l.InOperation() }.is_ok_and(|on| on.as_bool()))
}
impl Given_Impl {
    fn own(&self, kind: u16) -> Option<Vec<u8>> {
        match kind {
            k if k == CF_HDROP.0 => Some(self.list.clone()),
            k if k == formats().preferred => Some(self.wants?.to_le_bytes().into()),
            _ => None,
        }
    }
    fn has(&self, f: &FORMATETC) -> bool {
        let memory = f.tymed & TYMED_HGLOBAL.0 as u32 != 0;
        let preferred = f.cfFormat == formats().preferred && self.wants.is_some();
        let own = f.cfFormat == CF_HDROP.0 || preferred;
        let more = self.more.borrow();
        let is = |m: &&(FORMATETC, Kept)| m.0.cfFormat == f.cfFormat && m.0.tymed & f.tymed != 0;
        own && memory || more.iter().any(|m| is(&m))
    }
}
#[allow(non_snake_case)]
impl IDataObject_Impl for Given_Impl {
    fn GetData(&self, wanted: *const FORMATETC) -> Result<STGMEDIUM> {
        let f = unsafe { wanted.as_ref() }.ok_or(E_POINTER)?;
        let memory = f.tymed & TYMED_HGLOBAL.0 as u32 != 0;
        if let Some(bytes) = self.own(f.cfFormat).filter(|_| memory) {
            return medium_of(&bytes);
        }
        let more = self.more.borrow();
        let is = |m: &&(FORMATETC, Kept)| m.0.cfFormat == f.cfFormat && m.0.tymed & f.tymed != 0;
        match more.iter().find(is).map(|m| &m.1) {
            Some(Kept::Bytes(bytes)) => medium_of(bytes),
            Some(Kept::Stream(stream)) => Ok(STGMEDIUM {
                tymed: TYMED_ISTREAM.0 as u32,
                u: STGMEDIUM_0 {
                    pstm: ManuallyDrop::new(Some(stream.clone())),
                },
                pUnkForRelease: ManuallyDrop::new(None),
            }),
            None => Err(DV_E_FORMATETC.into()),
        }
    }
    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn QueryGetData(&self, wanted: *const FORMATETC) -> HRESULT {
        match unsafe { wanted.as_ref() } {
            Some(f) if self.has(f) => S_OK,
            _ => DV_E_FORMATETC,
        }
    }
    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        if let Some(out) = unsafe { out.as_mut() } {
            out.ptd = std::ptr::null_mut()
        }
        DATA_S_SAMEFORMATETC
    }
    fn SetData(&self, f: *const FORMATETC, medium: *const STGMEDIUM, ours: BOOL) -> Result<()> {
        let (f, m) = unsafe { (f.as_ref(), medium.as_ref()) };
        let (Some(f), Some(m)) = (f, m) else {
            return Err(E_POINTER.into());
        };
        let kept = unsafe {
            match m.tymed as i32 {
                t if t == TYMED_HGLOBAL.0 => Kept::Bytes(bytes_of(m.u.hGlobal)),
                t if t == TYMED_ISTREAM.0 => {
                    let stream = (*m.u.pstm).clone();
                    Kept::Stream(stream.ok_or(E_INVALIDARG)?)
                }
                _ => return Err(DV_E_TYMED.into()),
            }
        };
        if let Kept::Bytes(bytes) = &kept {
            let four = bytes.get(..4).and_then(|b| b.try_into().ok());
            if let Some(effect) = four.map(u32::from_le_bytes) {
                if f.cfFormat == formats().performed {
                    (self.said)(Said::Performed(effect))
                } else if f.cfFormat == formats().succeeded {
                    (self.said)(Said::Pasted(effect))
                }
            }
        }
        let kind = FORMATETC {
            tymed: m.tymed,
            ptd: std::ptr::null_mut(),
            ..*f
        };
        let mut more = self.more.borrow_mut();
        more.retain(|m| m.0.cfFormat != kind.cfFormat);
        more.push((kind, kept));
        if ours.as_bool() {
            // It is ours to let go now, and what was in it is kept.
            unsafe { ReleaseStgMedium(medium.cast_mut()) }
        }
        Ok(())
    }
    fn EnumFormatEtc(&self, way: u32) -> Result<IEnumFORMATETC> {
        if way != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let own = [Some(CF_HDROP.0), self.wants.map(|_| formats().preferred)];
        let own = own.into_iter().flatten();
        let mut all: Vec<_> = own.map(|k| format(k, -1, TYMED_HGLOBAL.0)).collect();
        all.extend(self.more.borrow().iter().map(|m| m.0));
        unsafe { SHCreateStdEnumFmtEtc(&all) }
    }
    fn DAdvise(
        &self,
        _: *const FORMATETC,
        _: u32,
        _: windows::core::Ref<IAdviseSink>,
    ) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

/// What a thread needs that gives files away, takes them, or reads the
/// clipboard. Such a thread has to take its messages.
pub struct Ole(());
impl Ole {
    pub fn begin() -> Option<Self> {
        unsafe { OleInitialize(None) }.ok().map(Self)
    }
}
impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}

// --- the clipboard -------------------------------------------------------

/// Have a window hear, by `WM_CLIPBOARDUPDATE`, whenever something is copied.
pub fn listen(hwnd: HWND, on: bool) -> bool {
    unsafe {
        match on {
            true => AddClipboardFormatListener(hwnd),
            false => RemoveClipboardFormatListener(hwnd),
        }
    }
    .is_ok()
}
/// The program that has put there what is on the clipboard.
pub fn owner() -> Option<u32> {
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(GetClipboardOwner().ok()?, Some(&mut process));
        (process != 0).then_some(process)
    }
}
/// Empty it, unless something was copied since it had this number.
pub fn clear(number: u32) {
    unsafe {
        if OpenClipboard(None).is_ok() {
            if GetClipboardSequenceNumber() == number {
                let _ = EmptyClipboard();
            }
            let _ = CloseClipboard();
        }
    }
}
/// Put it on the clipboard. Another program may have that open just now, and
/// then this fails and is to be tried once more.
pub fn put(object: &IDataObject) -> Result<()> {
    unsafe { OleSetClipboard(object) }
}
/// What was put there by this thread stays when it ends.
pub fn leave_it() {
    if is_ours() {
        unsafe {
            let _ = OleFlushClipboard();
        }
    }
}
/// Take away what this thread has put there. Nothing happens when somebody
/// has copied something else since.
pub fn take_back() {
    if is_ours() {
        unsafe {
            let _ = OleSetClipboard(None);
        }
    }
}
/// What is on the clipboard was put there by this thread with [`put`].
pub fn is_ours() -> bool {
    unsafe {
        let Ok(owner) = GetClipboardOwner() else {
            return false;
        };
        let own = GetWindowThreadProcessId(owner, None) == GetCurrentThreadId();
        // Text goes there by a window of our own.
        let mut name = [0; 32];
        let n = GetClassNameW(owner, &mut name) as usize;
        own && String::from_utf16_lossy(&name[..n]) == "CLIPBRDWNDCLASS"
    }
}
/// There is something on the clipboard that becomes a file. Nobody is asked
/// for that.
pub fn holds() -> bool {
    let f = formats();
    let all = [CF_HDROP.0, f.group, f.group_plain, f.png, CF_DIB.0];
    let there = |k: &u16| unsafe { IsClipboardFormatAvailable(u32::from(*k)) }.is_ok();
    all.iter().any(there) || there(&CF_UNICODETEXT.0)
}
/// Files of a drive lie there.
pub fn holds_files() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0.into()) }.is_ok()
}
/// Files lie there that are to be moved, as far as can be said without asking
/// whoever put them there.
pub fn may_be_cut() -> bool {
    let there = |k: u16| unsafe { IsClipboardFormatAvailable(u32::from(k)) }.is_ok();
    there(CF_HDROP.0) && there(formats().preferred)
}

// --- what another program offers -----------------------------------------

/// One file another program has only promised.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Promised {
    /// The name the program gives it, with folders before it. Nobody has
    /// looked at that yet: it may say anything.
    pub name: OsString,
    pub folder: bool,
    pub size: Option<u64>,
    /// When it was written, in the ticks of Windows.
    pub written: Option<i64>,
}
/// Ask again for as long as somebody else has the clipboard, which is a moment
/// as a rule. After a third of a second it is given up.
fn patiently<T>(
    mut ask: impl FnMut() -> Result<T>,
    is_held: impl Fn(&windows::core::Error) -> bool,
) -> Result<T> {
    let mut tries = 0;
    loop {
        match ask() {
            Err(e) if tries < 20 && is_held(&e) => {
                std::thread::sleep(std::time::Duration::from_millis(15))
            }
            done => return done,
        }
        tries += 1
    }
}
/// What a program has on the clipboard, or drags.
#[derive(Clone)]
pub struct Offer(IDataObject);
impl Offer {
    pub fn of(data: &IDataObject) -> Self {
        Self(data.clone())
    }
    /// The calling thread has to be one for windows, and to have begun OLE.
    pub fn clipboard() -> Result<Self> {
        patiently(|| unsafe { OleGetClipboard() }, |_| true).map(Self)
    }
    /// What there is of this kind. For each of them Windows opens the
    /// clipboard anew, and cannot while somebody else looks at it: a window of
    /// ours does so too, whenever something was copied.
    fn data(&self, wanted: &FORMATETC) -> Result<STGMEDIUM> {
        let is_held = |e: &windows::core::Error| e.code() == CLIPBRD_E_CANT_OPEN;
        patiently(|| unsafe { self.0.GetData(wanted) }, is_held)
    }
    fn has(&self, kind: u16, tymed: i32) -> bool {
        unsafe { self.0.QueryGetData(&format(kind, -1, tymed)) == S_OK }
    }
    fn bytes(&self, kind: u16) -> Option<Vec<u8>> {
        unsafe {
            let mut medium = self.data(&format(kind, -1, TYMED_HGLOBAL.0)).ok()?;
            let bytes =
                (medium.tymed == TYMED_HGLOBAL.0 as u32).then(|| bytes_of(medium.u.hGlobal));
            ReleaseStgMedium(&mut medium);
            bytes
        }
    }
    fn number(&self, kind: u16) -> Option<u32> {
        let bytes = self.bytes(kind)?;
        Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
    }
    pub fn has_files(&self) -> bool {
        self.has(CF_HDROP.0, TYMED_HGLOBAL.0)
    }
    pub fn has_promised(&self) -> bool {
        let f = formats();
        self.has(f.group, TYMED_HGLOBAL.0) || self.has(f.group_plain, TYMED_HGLOBAL.0)
    }
    /// It becomes a file: files, promised ones, a picture or a text.
    pub fn has_any(&self) -> bool {
        let others = [formats().png, CF_DIB.0, CF_UNICODETEXT.0];
        let there = |k: &u16| self.has(*k, TYMED_HGLOBAL.0);
        self.has_files() || self.has_promised() || others.iter().any(there)
    }
    /// Files that lie on a drive.
    pub fn files(&self) -> Option<Vec<PathBuf>> {
        let files = files_in(&self.bytes(CF_HDROP.0)?);
        (!files.is_empty()).then_some(files)
    }
    /// It names files, and one of them at least cannot be used. Then
    /// [`files`](Self::files) has none of them.
    pub fn is_misnamed(&self) -> bool {
        let list = self.bytes(CF_HDROP.0).unwrap_or_default();
        !names_in(&list).is_empty() && files_in(&list).is_empty()
    }
    /// What whoever offers it wants done with it.
    pub fn preferred(&self) -> Option<u32> {
        self.number(formats().preferred)
    }
    pub fn promised(&self) -> Option<Vec<Promised>> {
        let wide = self.bytes(formats().group).map(|b| promised_in(&b, true));
        wide.or_else(|| Some(promised_in(&self.bytes(formats().group_plain)?, false)))
            .filter(|all| !all.is_empty())
    }
    /// It comes from the internet, as far as the program says so.
    pub fn is_from_outside(&self) -> bool {
        // 3 is the internet, 4 a site that is not trusted.
        let zone = self.number(formats().zone);
        zone.map_or_else(|| self.address().is_some(), |z| z >= 3)
    }
    /// The page or the picture it was taken from.
    fn address(&self) -> Option<String> {
        let text = text_in(&self.bytes(formats().address)?);
        text.starts_with("http").then_some(text)
    }
    /// All bytes of a promised file, one part after another. An error of
    /// `take` ends it. True where the size that was promised is that of these
    /// bytes, so that with fewer it is not whole.
    pub fn content(
        &self,
        i: usize,
        size: Option<u64>,
        take: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
    ) -> std::io::Result<bool> {
        let any = TYMED_ISTREAM.0 | TYMED_HGLOBAL.0 | TYMED_ISTORAGE.0;
        unsafe {
            let data = |part| self.data(&format(formats().contents, part, any));
            // Some that have only one do not count it.
            let medium = data(i as i32).or_else(|e| if i == 0 { data(-1) } else { Err(e) });
            let mut medium = medium.map_err(std::io::Error::from)?;
            let done = match medium.tymed as i32 {
                t if t == TYMED_ISTREAM.0 => {
                    let stream = (*medium.u.pstm).clone();
                    let stream = stream.ok_or(std::io::ErrorKind::BrokenPipe);
                    let read = stream.map_err(Into::into);
                    read.and_then(|s| read_stream(&s, take)).map(|()| true)
                }
                t if t == TYMED_HGLOBAL.0 => {
                    let mut bytes = bytes_of(medium.u.hGlobal);
                    // The piece of memory may be larger than what is in it.
                    if let Some(size) = size {
                        bytes.truncate(usize::try_from(size).unwrap_or(usize::MAX))
                    }
                    take(&bytes).map(|()| true)
                }
                t if t == TYMED_ISTORAGE.0 => {
                    // Nobody can know beforehand how large that will be.
                    let storage = (*medium.u.pstg).clone();
                    let bytes = storage.map_or(Err(E_POINTER.into()), |s| storage_bytes(&s));
                    let bytes = bytes.map_err(std::io::Error::from);
                    bytes.and_then(|b| take(&b)).map(|()| false)
                }
                _ => Err(std::io::ErrorKind::Unsupported.into()),
            };
            ReleaseStgMedium(&mut medium);
            done
        }
    }
    /// A picture that is no file: a PNG as it is, or a bitmap without the
    /// head that a file of it has.
    pub fn picture(&self) -> Option<Picture> {
        if let Some(png) = self.bytes(formats().png) {
            return Some(Picture::Png(png));
        }
        self.bytes(CF_DIB.0).map(Picture::Bitmap)
    }
    pub fn text(&self) -> Option<String> {
        Some(text_in(&self.bytes(CF_UNICODETEXT.0)?)).filter(|t| !t.is_empty())
    }
    /// Say what has become of files that were offered to be moved. We have
    /// moved them ourselves, so there is nothing left to do: whoever offered
    /// them must not remove anything.
    pub fn is_moved(&self) {
        self.say(formats().logical, MOVE);
        self.say(formats().performed, NONE);
        self.say(formats().succeeded, NONE)
    }
    /// The same for a drop, which has another last word.
    pub fn is_dropped(&self) {
        self.say(formats().performed, NONE)
    }
    fn say(&self, kind: u16, effect: u32) {
        self.put(kind, &effect.to_le_bytes())
    }
    /// Hand something back to whoever offers this.
    fn put(&self, kind: u16, bytes: &[u8]) {
        unsafe {
            let Ok(mut medium) = medium_of(bytes) else {
                return;
            };
            let to = format(kind, -1, TYMED_HGLOBAL.0);
            // Many take nothing back.
            if self.0.SetData(&to, &medium, true).is_err() {
                ReleaseStgMedium(&mut medium)
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Png(Vec<u8>),
    Bitmap(Vec<u8>),
}
impl Picture {
    /// The picture as a file of its own, and the ending that goes with it.
    pub fn file(self) -> (Vec<u8>, &'static str) {
        match self {
            Self::Png(bytes) => (bytes, "png"),
            Self::Bitmap(dib) => {
                let at = |i: usize| {
                    let four = dib.get(i..i + 4).and_then(|b| b.try_into().ok());
                    four.map_or(0, u32::from_le_bytes)
                };
                // Head, masks and colours come before the pixels.
                let (head, bits, way) = (at(0), at(12) >> 16, at(16));
                let masks = if head == 40 && way == 3 { 12 } else { 0 };
                let colours = match (at(32), bits) {
                    (0, 1..=8) => 1 << bits,
                    (n, _) => n,
                };
                let from = 14 + head + masks + colours * 4;
                let mut out = Vec::with_capacity(dib.len() + 14);
                out.extend(b"BM");
                out.extend((dib.len() as u32 + 14).to_le_bytes());
                out.extend([0; 4]);
                out.extend(from.to_le_bytes());
                out.extend(dib);
                (out, "bmp")
            }
        }
    }
}
fn text_in(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}
/// The files in a list of promises. A list that says it has more than it has
/// room for is cut there.
fn promised_in(bytes: &[u8], wide: bool) -> Vec<Promised> {
    let (one, name) = if wide { (592, 520) } else { (332, 260) };
    let n = bytes.get(..4).and_then(|b| b.try_into().ok());
    let n = n.map_or(0, u32::from_le_bytes) as usize;
    let of = |d: &[u8]| {
        let four = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().expect("four of them"));
        let flags = four(0);
        let has = |flag: FD_FLAGS| flags & flag.0 as u32 != 0;
        let letters = &d[72..72 + name];
        let units: Vec<u16> = if wide {
            let pairs = letters.as_chunks::<2>().0.iter();
            let units = pairs.map(|b| u16::from_le_bytes(*b));
            units.take_while(|u| *u != 0).collect()
        } else {
            let end = letters.iter().position(|b| *b == 0);
            widened(&letters[..end.unwrap_or(name)])
        };
        let long = |high: usize, low: usize| u64::from(four(high)) << 32 | u64::from(four(low));
        Promised {
            name: OsString::from_wide(&units),
            folder: has(FD_ATTRIBUTES) && four(36) & 0x10 != 0,
            size: has(FD_FILESIZE).then(|| long(64, 68)),
            written: has(FD_WRITESTIME)
                .then(|| long(60, 56) as i64)
                .filter(|t| *t > 0),
        }
    };
    let rest = bytes.get(4..).unwrap_or_default();
    rest.chunks_exact(one).take(n).map(of).collect()
}
fn read_stream(
    stream: &IStream,
    take: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut part = vec![0u8; 256 * 1024];
    unsafe {
        // Some hand it over with its end in front.
        let _ = stream.Seek(0, STREAM_SEEK_SET, None);
        loop {
            let mut n = 0u32;
            let into = part.as_mut_ptr().cast();
            let r = stream.Read(into, part.len() as u32, Some(&mut n));
            r.ok().map_err(std::io::Error::from)?;
            if n == 0 {
                return Ok(());
            }
            take(&part[..(n as usize).min(part.len())])?
        }
    }
}
/// A mail of Outlook's is a small drive of its own. As a file it is that whole
/// drive.
fn storage_bytes(from: &IStorage) -> Result<Vec<u8>> {
    unsafe {
        let bytes = CreateILockBytesOnHGlobal(None, true)?;
        let mode = STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE;
        let to = StgCreateDocfileOnILockBytes(&bytes, mode, 0)?;
        from.CopyTo(None, None, &to)?;
        to.Commit(STGC_DEFAULT.0 as u32)?;
        let mut stat = STATSTG::default();
        bytes.Stat(&mut stat, STATFLAG_NONAME.0 as u32)?;
        let mut all = bytes_of(GetHGlobalFromILockBytes(&bytes)?);
        all.truncate(stat.cbSize as usize);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn a_list_of_files_comes_back_unit_for_unit() {
        // Half of a letter alone is no text, and may be a name.
        let odd = OsString::from_wide(&[67, 58, 92, 0xd83d, 46, 116]);
        let all = [r"C:\a b\ö.txt".into(), PathBuf::from(odd)];
        assert_eq!(files_in(&list_of(&all)), all);
        assert_eq!(
            files_in(&list_of(&[r"a.txt".into()])),
            [""; 0].map(PathBuf::from)
        );
        // One that cannot be used spoils the list, wherever it stands.
        for names in [[r"C:\x.txt", "y.txt"], [r"\x.txt", r"C:\y.txt"]] {
            assert!(files_in(&list_of(&names.map(PathBuf::from))).is_empty());
        }
        assert!(files_in(&[1, 2, 3]).is_empty());
        // An old program's.
        let mut old = vec![20, 0, 0, 0];
        old.extend([0; 16]);
        old.extend(b"C:\\x.txt\0C:\\y.txt\0\0");
        assert_eq!(
            files_in(&old),
            [r"C:\x.txt", r"C:\y.txt"].map(PathBuf::from)
        )
    }
    fn descriptor(name: &str, flags: i32, size: u64) -> Vec<u8> {
        let mut d = FILEDESCRIPTORW {
            dwFlags: flags as u32,
            nFileSizeHigh: (size >> 32) as u32,
            nFileSizeLow: size as u32,
            ..Default::default()
        };
        d.ftLastWriteTime.dwHighDateTime = 0x01db_0000;
        d.ftLastWriteTime.dwLowDateTime = 7;
        let mut letters = [0; 260];
        for (to, unit) in letters.iter_mut().zip(name.encode_utf16()) {
            *to = unit
        }
        d.cFileName = letters;
        let at = (&raw const d).cast::<u8>();
        unsafe { std::slice::from_raw_parts(at, size_of::<FILEDESCRIPTORW>()) }.to_vec()
    }
    #[test]
    fn promises_are_read_as_they_are() {
        let mut bytes = 9u32.to_le_bytes().to_vec();
        bytes.extend(descriptor(
            r"..\up.txt",
            FD_FILESIZE.0 | FD_WRITESTIME.0,
            5 << 32 | 3,
        ));
        bytes.extend(descriptor("plain", 0, 8));
        let all = promised_in(&bytes, true);
        assert_eq!(all.len(), 2, "no more than there is");
        assert_eq!(all[0].name, r"..\up.txt");
        assert_eq!(
            (all[0].size, all[0].written),
            (Some(5 << 32 | 3), Some(0x01db_0000_0000_0007))
        );
        assert_eq!(
            (all[1].size, all[1].written, all[1].folder),
            (None, None, false)
        );
        assert!(promised_in(&[1], true).is_empty())
    }
    #[test]
    fn what_is_given_is_offered_and_hears_what_became_of_it() {
        let _apartment = Apartment::enter();
        let heard = Rc::new(Cell::new(None));
        let hears = heard.clone();
        let paths = [PathBuf::from(r"C:\a.txt")];
        let object = give(list_of(&paths), Some(MOVE), move |s| hears.set(Some(s)));
        let offer = Offer::of(&object);
        assert!(offer.has_files() && offer.has_any() && !offer.has_promised());
        assert_eq!(offer.files().unwrap(), paths);
        assert_eq!(offer.preferred(), Some(MOVE));
        assert!(offer.text().is_none() && offer.picture().is_none());
        assert!(!offer.may_be_read_later() && !is_being_read(&object));
        offer.is_moved();
        // We have moved them, so the other one has nothing to remove.
        assert_eq!(heard.get(), Some(Said::Pasted(NONE)));
        offer.say(formats().performed, MOVE);
        assert_eq!(heard.get(), Some(Said::Performed(MOVE)));
        assert_eq!(offer.number(formats().logical), Some(MOVE));
        // It lists what it has, with what was added.
        unsafe {
            let all = object.EnumFormatEtc(DATADIR_GET.0 as u32).unwrap();
            let mut found = [FORMATETC::default(); 16];
            let mut n = 0;
            let _ = all.Next(&mut found, Some(&mut n));
            assert_eq!(n, 5)
        }
    }
    /// Files that are dragged, with their picture, the words others say to
    /// them, and somebody who goes on reading after the drop.
    #[test]
    fn what_is_dragged_has_its_picture_and_hears_when_it_was_read() {
        let _ole = Ole::begin().unwrap();
        let heard = Rc::new(Cell::new(None));
        let hears = heard.clone();
        let paths = [PathBuf::from(r"C:\a.txt")];
        let object = give(list_of(&paths), None, move |s| hears.set(Some(s)));
        let offer = Offer::of(&object);
        assert_eq!(offer.preferred(), None, "the keys say that");
        assert!(!offer.is_labelled());
        picture(&object, (2, 1), &[0, 0, 0, 255, 9, 9, 9, 255], (0, 0));
        // Whoever draws it finds it with the files.
        assert!(offer.has(formats_of("DragImageBits"), TYMED_HGLOBAL.0));
        let words = Words {
            mark: Mark::Move,
            text: "Move to %1".into(),
            name: "x".repeat(400),
        };
        offer.describe(&words);
        let bytes = offer.bytes(formats().description).unwrap();
        assert_eq!(&bytes[..4], DROPIMAGE_MOVE.0.to_le_bytes());
        assert_eq!(bytes.len(), 4 + 2 * 520);
        assert_eq!(bytes[4 + 520 + 2 * 259..], [0, 0], "the last one ends it");
        // Another thread reads it after the drop.
        assert!(offer.may_be_read_later() && is_being_read(&object));
        assert_eq!(heard.get(), None);
        let sent = offer.send().unwrap();
        sent.offer().unwrap().is_read(true, COPY);
        assert_eq!(heard.get(), Some(Said::Read(COPY)));
        assert!(!is_being_read(&object));
        // A second last word is none.
        heard.set(None);
        offer.is_read(true, MOVE);
        assert_eq!(heard.get(), None)
    }
    fn formats_of(name: &str) -> u16 {
        unsafe { RegisterClipboardFormatW(&windows::core::HSTRING::from(name)) as u16 }
    }
    #[test]
    fn a_bitmap_gets_the_head_of_a_file() {
        let dib = crate::clipboard::dib(1, 1, &[1, 2, 3, 255]);
        let (file, ending) = Picture::Bitmap(dib.clone()).file();
        assert_eq!((&file[..2], ending), (&b"BM"[..], "bmp"));
        assert_eq!(
            u32::from_le_bytes(file[2..6].try_into().unwrap()) as usize,
            file.len()
        );
        assert_eq!(u32::from_le_bytes(file[10..14].try_into().unwrap()), 54);
        assert_eq!(file[14..], dib)
    }
}
