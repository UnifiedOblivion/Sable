//! SAPI consumes the same resampled mono stream as the final WAV. The COM
//! object owns its PCM and never requests the default SAPI audio device.
use crate::mic::Feed;
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Media::{Audio::WAVEFORMATEX, Speech::*},
        System::Com::*,
    },
};

#[implement(ISpStreamFormat)]
struct Audio {
    data: Arc<Feed>,
    stop: Arc<AtomicBool>,
    cursor: AtomicUsize,
}

impl ISequentialStream_Impl for Audio_Impl {
    fn Read(&self, dst: *mut c_void, n: u32, read: *mut u32) -> HRESULT {
        if dst.is_null() {
            return E_POINTER;
        }
        let mut pcm = self.data.pcm.lock().unwrap();
        let start = self.cursor.load(Ordering::Acquire);
        while pcm.len() * 2 < start + n as usize
            && !self.data.closed.load(Ordering::Acquire)
            && !self.stop.load(Ordering::Acquire)
        {
            pcm = self
                .data
                .ready
                .wait_timeout(pcm, Duration::from_millis(80))
                .unwrap()
                .0;
        }
        let amount = if self.stop.load(Ordering::Acquire) {
            0
        } else {
            (pcm.len() * 2).saturating_sub(start).min(n as usize)
        };
        unsafe {
            if amount != 0 {
                std::ptr::copy_nonoverlapping(
                    pcm.as_ptr().cast::<u8>().add(start),
                    dst.cast(),
                    amount,
                )
            }
            if !read.is_null() {
                read.write(amount as u32)
            }
        }
        self.cursor.store(start + amount, Ordering::Release);
        if amount == n as usize {
            S_OK
        } else {
            S_FALSE
        }
    }
    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}
impl IStream_Impl for Audio_Impl {
    fn Seek(&self, delta: i64, origin: STREAM_SEEK, out: *mut u64) -> Result<()> {
        let size = self.data.pcm.lock().unwrap().len() * 2;
        let base = match origin {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => self.cursor.load(Ordering::Acquire),
            STREAM_SEEK_END => size,
            _ => return Err(E_INVALIDARG.into()),
        };
        let pos = base
            .checked_add_signed(delta as isize)
            .filter(|p| *p <= size)
            .ok_or(E_INVALIDARG)?;
        self.cursor.store(pos, Ordering::Release);
        if !out.is_null() {
            unsafe { out.write(pos as u64) }
        }
        Ok(())
    }
    fn Stat(&self, out: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if out.is_null() {
            return Err(E_POINTER.into());
        }
        let size = if self.data.closed.load(Ordering::Acquire) {
            self.data.pcm.lock().unwrap().len() as u64 * 2
        } else {
            (crate::mic::TAKE_SECONDS as u64 + 2) * crate::mic::TARGET_RATE as u64 * 2
        };
        unsafe {
            out.write(STATSTG {
                r#type: STGTY_STREAM.0 as u32,
                cbSize: size,
                ..Default::default()
            })
        }
        Ok(())
    }
    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }
    fn SetSize(&self, _: u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}
impl ISpStreamFormat_Impl for Audio_Impl {
    fn GetFormat(&self, id: *const GUID) -> Result<*mut WAVEFORMATEX> {
        if id.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            // sapi.h declares the GUID as an out parameter.
            id.cast_mut()
                .write(GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c));
            let ptr = CoTaskMemAlloc(size_of::<WAVEFORMATEX>()).cast::<WAVEFORMATEX>();
            if ptr.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            ptr.write(WAVEFORMATEX {
                wFormatTag: 1,
                nChannels: 1,
                nSamplesPerSec: 16000,
                nAvgBytesPerSec: 32000,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            });
            Ok(ptr)
        }
    }
}

pub fn transcribe(wav: &[u8], stop: &Arc<AtomicBool>) -> std::result::Result<String, String> {
    let bytes = wav
        .get(44..)
        .filter(|_| wav.starts_with(b"RIFF"))
        .ok_or("Expected PCM WAV")?;
    let data = Arc::new(Feed::default());
    let mut pcm = data.pcm.lock().unwrap();
    pcm.resize(3200, 0);
    pcm.extend(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes),
    );
    pcm.extend([0; 12800]);
    drop(pcm);
    data.closed.store(true, Ordering::Release);
    recognize(data, stop.clone(), |_| {})
}

pub fn recognize(
    data: Arc<Feed>,
    stop: Arc<AtomicBool>,
    mut update: impl FnMut(String),
) -> std::result::Result<String, String> {
    if crate::simulated() {
        return Err("Simulated capture".into());
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let mut run = || -> Result<String> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _com = Com;
            let recognizer: ISpRecognizer =
                CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)?;
            let stream: ISpStreamFormat = Audio {
                data: data.clone(),
                stop: stop.clone(),
                cursor: AtomicUsize::new(0),
            }
            .into();
            recognizer.SetInput(&stream.cast::<IUnknown>()?, false)?;
            let context = recognizer.CreateRecoContext()?;
            let interest = [SPEI_RECOGNITION, SPEI_HYPOTHESIS, SPEI_END_SR_STREAM]
                .iter()
                .fold((1u64 << 30) | (1 << 33), |bits, e| bits | (1 << e.0));
            context.SetInterest(interest, interest)?;
            context.SetNotifyWin32Event()?;
            let grammar = context.CreateGrammar(1)?;
            grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
            grammar.SetDictationState(SPRS_ACTIVE)?;
            recognizer.SetRecoState(SPRST_ACTIVE)?;
            let mut committed = String::new();
            let mut last = String::new();
            let mut done = false;
            let mut deadline = None;
            while !done && !stop.load(Ordering::Acquire) {
                if data.closed.load(Ordering::Acquire)
                    && Instant::now()
                        > *deadline.get_or_insert_with(|| {
                            Instant::now()
                                + Duration::from_secs(
                                    15 + data.pcm.lock().unwrap().len() as u64 / 16000,
                                )
                        })
                {
                    return Err(E_ABORT.into());
                }
                let _ = context.WaitForNotifyEvent(60);
                loop {
                    let mut ev = SPEVENT::default();
                    let mut count = 0;
                    context.GetEvents(1, &mut ev, &mut count)?;
                    if count == 0 {
                        break;
                    }
                    let id = ev._bitfield & 0xffff;
                    let kind = ev._bitfield >> 16;
                    if id == SPEI_END_SR_STREAM.0 {
                        done = true
                    }
                    let ptr = ev.lParam.0 as *mut c_void;
                    if ptr.is_null() {
                        continue;
                    }
                    if kind == SPET_LPARAM_IS_OBJECT.0 || kind == SPET_LPARAM_IS_TOKEN.0 {
                        let obj = IUnknown::from_raw(ptr);
                        if id == SPEI_RECOGNITION.0 || id == SPEI_HYPOTHESIS.0 {
                            let res: ISpRecoResult = obj.cast()?;
                            let mut text = PWSTR::null();
                            res.GetText(u32::MAX, u32::MAX, true, &mut text, None)?;
                            if !text.is_null() {
                                let part = text.to_string().unwrap_or_default();
                                CoTaskMemFree(Some(text.0.cast()));
                                last = format!("{committed} {part}").trim().into();
                                if id == SPEI_RECOGNITION.0 {
                                    committed = last.clone()
                                }
                                update(last.clone());
                            }
                        }
                    } else if kind == SPET_LPARAM_IS_POINTER.0 || kind == SPET_LPARAM_IS_STRING.0 {
                        CoTaskMemFree(Some(ptr))
                    }
                }
            }
            let _ = grammar.SetDictationState(SPRS_INACTIVE);
            let _ = recognizer.SetRecoState(SPRST_INACTIVE_WITH_PURGE);
            Ok(if committed.is_empty() {
                last
            } else {
                committed
            })
        }
    };
    run().map_err(|e| format!("Windows Offline speech recognition unavailable ({e})"))
}
