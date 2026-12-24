//! One picture for a surface. Direct2D draws into a WIC bitmap, and Windows
//! takes a layered window from a DIB. WIC's own bitmaps bring their own
//! memory, so every surface kept its picture twice and copied each frame from
//! one to the other. A `Page` is a WIC bitmap over the memory of the DIB.
use super::*;
use platform_win::Bitmap;
use windows::core::{implement, IUnknownImpl, Ref, GUID};
use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, WINCODEC_ERR_PALETTEUNAVAILABLE};

/// `dib`, whose pixels are at `pixels`, as a bitmap Direct2D can draw into:
/// premultiplied BGRA rows, the first one on top. It lives for as long as
/// anything holds the bitmap.
pub(crate) fn page(dib: Bitmap, pixels: *mut u8, (width, height): (u32, u32)) -> IWICBitmap {
    Page {
        _dib: dib,
        pixels,
        width,
        height,
    }
    .into()
}

/// The bitmap, and what Direct2D holds while it draws into it. One thread
/// draws a surface and hands it to Windows, so there is nobody to keep out
/// and the lock can be the bitmap itself: a frame takes no memory for it.
#[implement(IWICBitmap, IWICBitmapLock)]
struct Page {
    _dib: Bitmap,
    pixels: *mut u8,
    width: u32,
    height: u32,
}
impl Page {
    fn size(&self, width: *mut u32, height: *mut u32) -> Result<()> {
        unsafe {
            *width = self.width;
            *height = self.height
        }
        Ok(())
    }
}
impl IWICBitmapSource_Impl for Page_Impl {
    fn GetSize(&self, width: *mut u32, height: *mut u32) -> Result<()> {
        self.size(width, height)
    }
    fn GetPixelFormat(&self) -> Result<GUID> {
        Ok(GUID_WICPixelFormat32bppPBGRA)
    }
    fn GetResolution(&self, x: *mut f64, y: *mut f64) -> Result<()> {
        unsafe {
            *x = 96.;
            *y = 96.
        }
        Ok(())
    }
    fn CopyPalette(&self, _: Ref<IWICPalette>) -> Result<()> {
        Err(WINCODEC_ERR_PALETTEUNAVAILABLE.into())
    }
    /// Direct2D draws through the lock, and the shell reads the DIB.
    fn CopyPixels(&self, _: *const WICRect, _: u32, _: u32, _: *mut u8) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IWICBitmap_Impl for Page_Impl {
    /// Direct2D takes the whole of a target. A part is refused.
    fn Lock(&self, part: *const WICRect, _: u32) -> Result<IWICBitmapLock> {
        let whole = unsafe { part.as_ref() }.is_none_or(|r| {
            (r.X, r.Y) == (0, 0) && (r.Width, r.Height) == (self.width as i32, self.height as i32)
        });
        if whole {
            Ok(self.to_interface())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    fn SetPalette(&self, _: Ref<IWICPalette>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetResolution(&self, _: f64, _: f64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IWICBitmapLock_Impl for Page_Impl {
    fn GetSize(&self, width: *mut u32, height: *mut u32) -> Result<()> {
        self.size(width, height)
    }
    fn GetStride(&self) -> Result<u32> {
        Ok(self.width * 4)
    }
    fn GetDataPointer(&self, size: *mut u32, data: *mut *mut u8) -> Result<()> {
        unsafe {
            *size = self.width * 4 * self.height;
            *data = self.pixels
        }
        Ok(())
    }
    fn GetPixelFormat(&self) -> Result<GUID> {
        Ok(GUID_WICPixelFormat32bppPBGRA)
    }
}
