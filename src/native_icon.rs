//! Native Windows icon extraction for application tiles.
//!
//! `SHGetFileInfoW` supplies the icon that Explorer uses for an executable or
//! a Shell link. The icon is converted to RGBA and encoded as a minimal PNG
//! so GPUI can decode it through its normal image asset pipeline.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;

use gpui::{Image, ImageFormat};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellLinkW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
    SLGP_RAWPATH, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{Interface, PCWSTR};

pub type AppImage = Arc<Image>;

/// Load the icon Explorer shows for `path`. Returns `None` for missing files.
///
/// `SHGetFileInfoW` requires COM for `.lnk` shortcuts; initialize it here so
/// icon loading works independently of the detection pass.
pub fn load(path: &str) -> Option<AppImage> {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let com_owned = hr.0 == 0; // S_OK; S_FALSE means already initialized
    let result = load_inner(path);
    if com_owned {
        unsafe { CoUninitialize() };
    }
    result
}

fn load_inner(path: &str) -> Option<AppImage> {
    if path.trim().is_empty() {
        return None;
    }
    if let Some(image) = extract(path) {
        return Some(image);
    }
    if path.to_ascii_lowercase().ends_with(".lnk") {
        if let Some(image) = resolve_lnk_icon(path) {
            return Some(image);
        }
    }
    // A shortcut with a broken or unresolved icon can still expose its
    // target executable's icon.
    if let Some(target) = crate::detect::lnk_target(path) {
        let expanded = expand_env(&target);
        if let Some(image) = extract(&expanded) {
            return Some(image);
        }
        // Targets such as `explorer.exe shell:::{GUID}` carry arguments.
        if let Some(first) = expanded.split_whitespace().next() {
            return extract(first);
        }
    }
    None
}

/// Expand `%VAR%` references (SLGP_RAWPATH returns unexpanded paths such as
/// `%windir%\system32\taskmgr.exe`).
fn expand_env(raw: &str) -> String {
    let mut out = raw.to_string();
    for _ in 0..4 {
        let Some(start) = out.find('%') else { break };
        let Some(rel_end) = out[start + 1..].find('%') else {
            break;
        };
        let end = start + 1 + rel_end;
        let key = &out[start + 1..end];
        if key.is_empty() || key.contains('\\') || key.contains('/') {
            break;
        }
        match std::env::var(key) {
            Ok(value) => out.replace_range(start..end + 1, &value),
            Err(_) => break,
        }
    }
    out
}

/// Resolve the real icon behind a Shell link via COM: first the link target,
/// then its explicit icon location (used by Control Panel / virtual folders).
fn resolve_lnk_icon(path: &str) -> Option<AppImage> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide_link = to_wide(path);
        persist.Load(PCWSTR(wide_link.as_ptr()), STGM_READ).ok()?;

        let mut target = [0u16; 1024];
        if link
            .GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .is_ok()
        {
            let expanded = expand_env(&from_wide(&target));
            if let Some(image) = extract(&expanded) {
                return Some(image);
            }
            if let Some(first) = expanded.split_whitespace().next()
                && let Some(image) = extract(first)
            {
                return Some(image);
            }
        }

        let mut icon_path = [0u16; 1024];
        let mut index = 0i32;
        if link.GetIconLocation(&mut icon_path, &mut index).is_ok() {
            let expanded = expand_env(&from_wide(&icon_path));
            if !expanded.is_empty() {
                let wide_icon = to_wide(&expanded);
                let mut large = HICON::default();
                let count =
                    ExtractIconExW(PCWSTR(wide_icon.as_ptr()), index, Some(&mut large), None, 1);
                if count > 0 && !large.0.is_null() {
                    let png = icon_to_png(large);
                    let _ = DestroyIcon(large);
                    if let Some(bytes) = png {
                        return Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                    }
                }
                return extract(&expanded);
            }
        }
        None
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn extract(path: &str) -> Option<AppImage> {
    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut shell_info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shell_info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || shell_info.hIcon.0.is_null() {
        return None;
    }

    let png = icon_to_png(shell_info.hIcon);
    unsafe {
        let _ = DestroyIcon(shell_info.hIcon);
    }
    png.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}

fn icon_to_png(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        // 1-bit icons have no color bitmap. The letter-based fallback is
        // clearer than a hand-built monochrome conversion.
        if info.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
            return None;
        }

        let (width, height) = bitmap_size(info.hbmColor)?;
        if width <= 0 || height <= 0 || width > 256 || height > 256 {
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
            return None;
        }
        let width = width as usize;
        let height = height as usize;

        let hdc = GetDC(None);
        let mut color = vec![0u8; width * height * 4];
        let mut color_info = dib_header(width, height, 32);
        let color_rows = GetDIBits(
            hdc,
            info.hbmColor,
            0,
            height as u32,
            Some(color.as_mut_ptr().cast()),
            &mut color_info,
            DIB_RGB_COLORS,
        );

        let stride = width.div_ceil(32) * 4;
        let mut mask = vec![0u8; stride * height];
        let mut mask_info = dib_header(width, height, 1);
        let mask_rows = GetDIBits(
            hdc,
            info.hbmMask,
            0,
            height as u32,
            Some(mask.as_mut_ptr().cast()),
            &mut mask_info,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(None, hdc);
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));

        if color_rows <= 0 {
            return None;
        }
        // Some icons ship an empty AND mask; in that case use the color
        // bitmap's alpha channel (or make it fully opaque).
        let mask_used = mask_rows > 0 && mask.iter().any(|byte| *byte != 0);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let src = (y * width + x) * 4;
                let masked = mask_used && (mask[y * stride + x / 8] & (0x80 >> (x % 8))) != 0;
                rgba.push(color[src + 2]);
                rgba.push(color[src + 1]);
                rgba.push(color[src]);
                if masked {
                    rgba.push(0);
                } else {
                    rgba.push(if color[src + 3] == 0 {
                        255
                    } else {
                        color[src + 3]
                    });
                }
            }
        }
        Some(png_encode(width as u32, height as u32, &rgba))
    }
}

fn dib_header(width: usize, height: usize, bits: u16) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: bits,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

unsafe fn bitmap_size(bitmap: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<(i32, i32)> {
    let mut value = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut value as *mut BITMAP).cast()),
        )
    };
    (read > 0).then_some((value.bmWidth, value.bmHeight))
}

/// Minimal PNG writer using zlib stored (uncompressed) deflate blocks.
pub(crate) fn png_encode(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    let stride = width as usize * 4;
    for y in 0..height as usize {
        raw.push(0); // filter: none
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    png_chunk(&mut out, b"IEND", &[]);
    out
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let mut crc_input = Vec::with_capacity(4 + payload.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(payload);
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = data.chunks(65535).collect();
    let last = chunks.len().saturating_sub(1);
    for (index, chunk) in chunks.into_iter().enumerate() {
        let final_block = index == last;
        out.push(if final_block { 1 } else { 0 });
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    let mut adler = (1u32, 0u32);
    for byte in data {
        adler.0 = (adler.0 + *byte as u32) % 65521;
        adler.1 = (adler.1 + adler.0) % 65521;
    }
    out.extend_from_slice(&((adler.1 << 16) | adler.0).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_zlib_roundtrip_header() {
        let bytes = zlib_stored(b"hello");
        assert_eq!(&bytes[..2], &[0x78, 0x01]);
        assert_eq!(bytes[2], 1); // final stored block
        assert_eq!(
            &bytes[3..7],
            &5u16
                .to_le_bytes()
                .iter()
                .chain((!5u16).to_le_bytes().iter())
                .copied()
                .collect::<Vec<u8>>()[..]
        );
    }

    #[test]
    fn png_has_rgba_ihdr() {
        let png = png_encode(1, 1, &[10, 20, 30, 255]);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[24..29], &[8, 6, 0, 0, 0]);
    }
}
