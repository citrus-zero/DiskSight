use super::FileTreeRow;
use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use lru::LruCache;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::ffi::c_void;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

const SYSTEM_ICON_SIZE: u32 = 16;
const SYSTEM_ICON_CACHE_CAPACITY: usize = 512;

thread_local! {
    static SYSTEM_ICON_CACHE: RefCell<LruCache<String, Option<Arc<RenderImage>>>> =
        RefCell::new(LruCache::new(
            NonZeroUsize::new(SYSTEM_ICON_CACHE_CAPACITY).expect("system icon cache capacity must be non-zero"),
        ));
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct SystemIconRequest {
    key: String,
    source_path: String,
    is_dir: bool,
    is_open: bool,
    use_file_attributes: bool,
}

pub(crate) fn system_icon_for_row(row: &FileTreeRow) -> Option<Arc<RenderImage>> {
    #[cfg(windows)]
    {
        let request = system_icon_request(row);
        if let Some(cached) =
            SYSTEM_ICON_CACHE.with(|cache| cache.borrow_mut().get(&request.key).cloned())
        {
            return cached;
        }

        let icon = load_system_icon(&request);
        SYSTEM_ICON_CACHE.with(|cache| {
            cache.borrow_mut().put(request.key, icon.clone());
        });
        icon
    }

    #[cfg(not(windows))]
    {
        let _ = row;
        None
    }
}

#[cfg(windows)]
fn system_icon_request(row: &FileTreeRow) -> SystemIconRequest {
    if row.is_dir {
        if is_drive_root(&row.path) {
            return SystemIconRequest {
                key: format!("drive:{}", row.path.to_ascii_lowercase()),
                source_path: row.path.clone(),
                is_dir: true,
                is_open: row.is_expanded,
                use_file_attributes: false,
            };
        }

        return SystemIconRequest {
            key: format!("dir:{}", if row.is_expanded { "open" } else { "closed" }),
            source_path: "folder".to_string(),
            is_dir: true,
            is_open: row.is_expanded,
            use_file_attributes: true,
        };
    }

    let extension = Path::new(&row.path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .unwrap_or_default();
    let source_path = if extension.is_empty() {
        "file".to_string()
    } else {
        format!("file.{extension}")
    };

    SystemIconRequest {
        key: format!("file:{extension}"),
        source_path,
        is_dir: false,
        is_open: false,
        use_file_attributes: true,
    }
}

#[cfg(windows)]
fn is_drive_root(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() == 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

#[cfg(windows)]
fn load_system_icon(request: &SystemIconRequest) -> Option<Arc<RenderImage>> {
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, HGDIOBJ, SelectObject,
    };
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
    use windows::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_OPENICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
        SHGetFileInfoW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx};
    use windows::core::PCWSTR;

    let mut file_info = SHFILEINFOW::default();
    let mut flags = SHGFI_ICON | SHGFI_SMALLICON;
    if request.is_open {
        flags |= SHGFI_OPENICON;
    }
    if request.use_file_attributes {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }

    let attributes = if request.is_dir {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let path = wide_null(&request.source_path);
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(path.as_ptr()),
            attributes,
            Some(&mut file_info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if result == 0 || file_info.hIcon.is_invalid() {
        return None;
    }

    let mut bitmap_info = BITMAPINFO::default();
    bitmap_info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: SYSTEM_ICON_SIZE as i32,
        biHeight: -(SYSTEM_ICON_SIZE as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: SYSTEM_ICON_SIZE * SYSTEM_ICON_SIZE * 4,
        ..BITMAPINFOHEADER::default()
    };

    let mut bits: *mut c_void = std::ptr::null_mut();
    let bitmap =
        unsafe { CreateDIBSection(None, &bitmap_info, DIB_RGB_COLORS, &mut bits, None, 0).ok()? };
    if bits.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            let _ = DestroyIcon(file_info.hIcon);
        }
        return None;
    }

    let hdc = unsafe { CreateCompatibleDC(None) };
    if hdc.is_invalid() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            let _ = DestroyIcon(file_info.hIcon);
        }
        return None;
    }

    let old_object = unsafe { SelectObject(hdc, HGDIOBJ::from(bitmap)) };
    let byte_len = (SYSTEM_ICON_SIZE * SYSTEM_ICON_SIZE * 4) as usize;
    unsafe {
        std::ptr::write_bytes(bits, 0, byte_len);
    }

    let draw_result = unsafe {
        DrawIconEx(
            hdc,
            0,
            0,
            file_info.hIcon,
            SYSTEM_ICON_SIZE as i32,
            SYSTEM_ICON_SIZE as i32,
            0,
            None,
            DI_NORMAL,
        )
    };

    let pixels = if draw_result.is_ok() {
        let pixels = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), byte_len) };
        Some(pixels.to_vec())
    } else {
        None
    };

    unsafe {
        if !old_object.is_invalid() {
            let _ = SelectObject(hdc, old_object);
        }
        let _ = DeleteDC(hdc);
        let _ = DeleteObject(HGDIOBJ::from(bitmap));
        let _ = DestroyIcon(file_info.hIcon);
    }

    pixels.and_then(render_image_from_bgra)
}

#[cfg(windows)]
fn render_image_from_bgra(mut pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    if pixels.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        for pixel in pixels.chunks_exact_mut(4) {
            if pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0 {
                pixel[3] = u8::MAX;
            }
        }
    }

    let buffer = ImageBuffer::<Rgba<u8>, _>::from_raw(SYSTEM_ICON_SIZE, SYSTEM_ICON_SIZE, pixels)?;
    Some(Arc::new(RenderImage::new(SmallVec::from_const([
        Frame::new(buffer),
    ]))))
}

#[cfg(windows)]
fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn drive_root_detection_accepts_windows_roots() {
        assert!(is_drive_root(r"C:\"));
        assert!(is_drive_root("d:/"));
        assert!(!is_drive_root(r"C:\Users"));
        assert!(!is_drive_root("folder"));
    }
}
