#[cfg(windows)]
use std::{
    collections::HashMap,
    ffi::c_void,
    io::Cursor,
    mem::size_of,
    os::windows::ffi::OsStrExt,
    sync::{Mutex, OnceLock},
};

#[cfg(windows)]
use base64::{engine::general_purpose::STANDARD, Engine};
#[cfg(windows)]
use image::{DynamicImage, ImageFormat, RgbaImage};
#[cfg(windows)]
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HWND,
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetDIBits,
            ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
            HDC, HGDIOBJ, RGBQUAD,
        },
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        UI::{
            Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON},
            WindowsAndMessaging::{
                DestroyIcon, DrawIconEx, GetIconInfo, DI_NORMAL, HICON, ICONINFO,
            },
        },
    },
};

#[cfg(windows)]
const ICON_SIZE: i32 = 32;

#[cfg(windows)]
static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

#[cfg(windows)]
pub fn get_app_icon(pid: u32) -> Result<Option<String>, String> {
    let Some(path) = audio_engine::backend::wasapi::process_image_path(pid) else {
        return Ok(None);
    };
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(icon) = cache
        .lock()
        .map_err(|error| format!("app icon cache lock failed: {error}"))?
        .get(&path)
        .cloned()
    {
        return Ok(icon);
    }

    let icon = extract_icon_png(&path)?
        .map(|png| format!("data:image/png;base64,{}", STANDARD.encode(png)));
    cache
        .lock()
        .map_err(|error| format!("app icon cache lock failed: {error}"))?
        .insert(path, icon.clone());
    Ok(icon)
}

#[cfg(not(windows))]
pub fn get_app_icon(_pid: u32) -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(windows)]
struct OwnedIcon(HICON);

#[cfg(windows)]
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(windows)]
struct ScreenDc(HDC);

#[cfg(windows)]
impl Drop for ScreenDc {
    fn drop(&mut self) {
        let _ = unsafe { ReleaseDC(HWND::default(), self.0) };
    }
}

#[cfg(windows)]
struct MemoryDc(HDC);

#[cfg(windows)]
impl Drop for MemoryDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

#[cfg(windows)]
struct OwnedBitmap(HBITMAP);

#[cfg(windows)]
impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { DeleteObject(self.0) };
        }
    }
}

#[cfg(windows)]
struct MaskBitmapInfo {
    _header: BITMAPINFOHEADER,
    _colors: [RGBQUAD; 2],
}

#[cfg(windows)]
fn extract_icon_png(path: &str) -> Result<Option<Vec<u8>>, String> {
    let wide_path = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let mut file_info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide_path.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut file_info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || file_info.hIcon.0.is_null() {
        return Ok(None);
    }
    let icon = OwnedIcon(file_info.hIcon);
    let screen = ScreenDc(unsafe { GetDC(None) });
    if screen.0.is_invalid() {
        return Err("could not acquire a Windows device context for the app icon".into());
    }

    let bitmap_info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_SIZE,
            biHeight: -ICON_SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (ICON_SIZE * ICON_SIZE * 4) as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = std::ptr::null_mut();
    let bitmap = OwnedBitmap(
        unsafe { CreateDIBSection(screen.0, &bitmap_info, DIB_RGB_COLORS, &mut pixels, None, 0) }
            .map_err(|error| format!("could not create app icon bitmap: {error}"))?,
    );
    if pixels.is_null() {
        return Err("Windows returned an empty app icon bitmap".into());
    }

    let memory = MemoryDc(unsafe { CreateCompatibleDC(screen.0) });
    if memory.0.is_invalid() {
        return Err("could not create a memory device context for the app icon".into());
    }
    let previous: HGDIOBJ = unsafe { SelectObject(memory.0, bitmap.0) };
    if previous.is_invalid() {
        return Err("could not select the app icon bitmap".into());
    }
    let draw_result = unsafe {
        DrawIconEx(
            memory.0, 0, 0, icon.0, ICON_SIZE, ICON_SIZE, 0, None, DI_NORMAL,
        )
    };
    unsafe {
        SelectObject(memory.0, previous);
    }
    draw_result.map_err(|error| format!("could not draw the app icon: {error}"))?;

    let bgra = unsafe {
        std::slice::from_raw_parts(pixels.cast::<u8>(), (ICON_SIZE * ICON_SIZE * 4) as usize)
    };
    let pixels = bgra.as_chunks::<4>().0;
    let has_alpha = pixels.iter().any(|pixel| pixel[3] != 0);
    let mask_alpha = if has_alpha {
        None
    } else {
        icon_mask_alpha(screen.0, icon.0)
    };
    if !has_alpha && mask_alpha.is_none() {
        return Ok(None);
    }

    let mut rgba = Vec::with_capacity(bgra.len());
    for (index, pixel) in pixels.iter().enumerate() {
        let alpha = if has_alpha {
            pixel[3]
        } else {
            mask_alpha.as_ref().expect("checked above")[index]
        };
        let unpremultiply = |channel: u8| {
            if alpha == 0 || alpha == 255 {
                channel
            } else {
                ((u16::from(channel) * 255 + u16::from(alpha) / 2) / u16::from(alpha)).min(255)
                    as u8
            }
        };
        rgba.extend_from_slice(&[
            unpremultiply(pixel[2]),
            unpremultiply(pixel[1]),
            unpremultiply(pixel[0]),
            alpha,
        ]);
    }

    let image = RgbaImage::from_raw(ICON_SIZE as u32, ICON_SIZE as u32, rgba)
        .ok_or_else(|| "could not encode the app icon pixels".to_string())?;
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|error| format!("could not encode app icon as PNG: {error}"))?;
    Ok(Some(png.into_inner()))
}

#[cfg(windows)]
fn icon_mask_alpha(device_context: HDC, icon: HICON) -> Option<Vec<u8>> {
    let mut icon_info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut icon_info).ok()? };
    let _color_bitmap = OwnedBitmap(icon_info.hbmColor);
    let mask_bitmap = OwnedBitmap(icon_info.hbmMask);
    if mask_bitmap.0.is_invalid() {
        return None;
    }

    let mut info = MaskBitmapInfo {
        _header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_SIZE,
            biHeight: -ICON_SIZE,
            biPlanes: 1,
            biBitCount: 1,
            biCompression: BI_RGB.0,
            biSizeImage: (ICON_SIZE * 4) as u32,
            biClrUsed: 2,
            ..Default::default()
        },
        _colors: [
            RGBQUAD::default(),
            RGBQUAD {
                rgbBlue: 255,
                rgbGreen: 255,
                rgbRed: 255,
                rgbReserved: 0,
            },
        ],
    };
    let mut bits = vec![0u8; (ICON_SIZE * 4) as usize];
    let copied = unsafe {
        GetDIBits(
            device_context,
            mask_bitmap.0,
            0,
            ICON_SIZE as u32,
            Some(bits.as_mut_ptr().cast::<c_void>()),
            (&mut info as *mut MaskBitmapInfo).cast::<BITMAPINFO>(),
            DIB_RGB_COLORS,
        )
    };
    if copied != ICON_SIZE {
        return None;
    }

    let mut alpha = Vec::with_capacity((ICON_SIZE * ICON_SIZE) as usize);
    for y in 0..ICON_SIZE as usize {
        for x in 0..ICON_SIZE as usize {
            let transparent = bits[y * 4 + x / 8] & (0x80 >> (x % 8)) != 0;
            alpha.push(if transparent { 0 } else { 255 });
        }
    }
    Some(alpha)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn current_executable_icon_is_a_png_data_url() {
        let icon = get_app_icon(std::process::id())
            .expect("app icon extraction succeeds")
            .expect("current executable has a shell icon");
        let encoded = icon
            .strip_prefix("data:image/png;base64,")
            .expect("icon uses a PNG data URL");
        let png = STANDARD.decode(encoded).expect("icon data URL decodes");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
