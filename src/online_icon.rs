//! Best-effort online icon fallback for applications whose real icon cannot
//! be extracted locally. Queries the public Iconify API over HTTPS via WinHTTP,
//! caches downloaded PNGs under `%APPDATA%\MWToolBox\icon_cache`, and silently
//! falls back when offline or when no matching icon exists.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Image, ImageFormat};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_CONNECT_TIMEOUT, WINHTTP_OPTION_RECEIVE_TIMEOUT, WINHTTP_OPTION_SEND_TIMEOUT,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption,
};
use windows::core::PCWSTR;

const SEARCH_URL: &str = "https://api.iconify.design/search?query=";
const ICON_BASE: &str = "https://api.iconify.design/";
const ICON_SUFFIX: &str = ".svg?width=64&height=64";
const RASTER_SIZE: u32 = 64;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const TIMEOUT_MS: u32 = 6000;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn cache_dir() -> Option<PathBuf> {
    let base = dirs::config_dir()?;
    let dir = base.join("MWToolBox").join("icon_cache");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn cache_key(name: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.to_lowercase().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn percent_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for byte in s.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

/// Read proxy configuration from standard environment variables, which WinHTTP
/// does not consult automatically (it only reads WinINET / system settings).
fn proxy_config(host: &str) -> (WINHTTP_ACCESS_TYPE, String) {
    let bypass = std::env::var("NO_PROXY")
        .or_else(|_| std::env::var("no_proxy"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if bypass.split(',').any(|entry| {
        let entry = entry.trim();
        !entry.is_empty() && (entry == "*" || host == entry || host.ends_with(&format!(".{entry}")))
    }) {
        return (WINHTTP_ACCESS_TYPE_NO_PROXY, String::new());
    }
    let raw = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("https_proxy"))
        .or_else(|_| std::env::var("HTTP_PROXY"))
        .or_else(|_| std::env::var("http_proxy"))
        .unwrap_or_default();
    let authority = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    if authority.is_empty() {
        (WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, String::new())
    } else {
        (WINHTTP_ACCESS_TYPE_NAMED_PROXY, authority)
    }
}

fn split_url(url: &str) -> Option<(bool, String, u16, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let secure = scheme.eq_ignore_ascii_case("https");
    let (authority, path) = rest.split_once('/')?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (authority.to_string(), if secure { 443 } else { 80 }),
    };
    Some((secure, host, port, format!("/{path}")))
}

fn https_get(url: &str) -> Option<Vec<u8>> {
    let (secure, host, port, path) = split_url(url)?;
    let (access, proxy) = proxy_config(&host);
    let agent = wide("MWToolBox/0.1");
    let proxy_w = wide(&proxy);
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            access,
            PCWSTR(proxy_w.as_ptr()),
            PCWSTR(std::ptr::null()),
            0,
        )
    };
    if session.is_null() {
        return None;
    }
    for option in [
        WINHTTP_OPTION_CONNECT_TIMEOUT,
        WINHTTP_OPTION_SEND_TIMEOUT,
        WINHTTP_OPTION_RECEIVE_TIMEOUT,
    ] {
        let timeout = TIMEOUT_MS.to_ne_bytes();
        unsafe {
            let _ = WinHttpSetOption(Some(session), option, Some(&timeout));
        }
    }

    let host_w = wide(&host);
    let connect = unsafe { WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0) };
    if connect.is_null() {
        unsafe {
            let _ = WinHttpCloseHandle(session);
        }
        return None;
    }

    let verb = wide("GET");
    let path_w = wide(&path);
    let flags: WINHTTP_OPEN_REQUEST_FLAGS = if secure {
        WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    let request = unsafe {
        WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR(std::ptr::null()),
            PCWSTR(std::ptr::null()),
            std::ptr::null(),
            flags,
        )
    };
    if request.is_null() {
        unsafe {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
        }
        return None;
    }

    let ok = unsafe {
        WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok()
    };
    if !ok {
        unsafe {
            let _ = WinHttpCloseHandle(request);
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
        }
        return None;
    }

    let mut status = 0u32;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    unsafe {
        let _ = WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR(std::ptr::null()),
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        );
    }

    let mut body = Vec::new();
    if (200..300).contains(&status) {
        let mut chunk = [0u8; 16384];
        loop {
            let mut read = 0u32;
            unsafe {
                if WinHttpReadData(
                    request,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                )
                .is_err()
                    || read == 0
                {
                    break;
                }
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > MAX_BYTES {
                body.clear();
                break;
            }
        }
    }
    unsafe {
        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
    }
    (!body.is_empty()).then_some(body)
}

fn as_image(bytes: Vec<u8>) -> Option<Arc<Image>> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}

/// Rasterize an Iconify SVG into a square RGBA PNG using the `resvg` renderer
/// that GPUI already ships in its dependency tree.
fn svg_to_png(svg: &[u8]) -> Option<Vec<u8>> {
    use resvg::tiny_skia::{Pixmap, Transform};
    use resvg::usvg::{Options, Tree};

    let tree = Tree::from_data(svg, &Options::default()).ok()?;
    let size = tree.size();
    let scale = (RASTER_SIZE as f32 / size.width().max(size.height())).min(4.0);
    let mut pixmap = Pixmap::new(RASTER_SIZE, RASTER_SIZE)?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(crate::native_icon::png_encode(
        RASTER_SIZE,
        RASTER_SIZE,
        pixmap.data(),
    ))
}

/// Resolve an icon for `name` from the network, using a local PNG cache.
/// Intended to be called on a background thread.
pub fn fetch(name: &str) -> Option<Arc<Image>> {
    let dir = cache_dir()?;
    let key = cache_key(name);
    let cache = dir.join(format!("{key}.png"));
    let miss = dir.join(format!("{key}.miss"));
    if let Ok(bytes) = std::fs::read(&cache)
        && let Some(image) = as_image(bytes)
    {
        return Some(image);
    }
    if miss.exists() {
        return None;
    }

    let query = percent_encode(name);
    let search_url = format!("{SEARCH_URL}{query}&limit=5");
    let json: serde_json::Value = serde_json::from_slice(&https_get(&search_url)?).ok()?;
    let icons = json.get("icons")?.as_array()?;
    // Prefer brand logos, then any remaining match.
    let chosen = icons
        .iter()
        .filter_map(|v| v.as_str())
        .find(|s| s.starts_with("logos:") || s.starts_with("simple-icons:"))
        .or_else(|| icons.iter().filter_map(|v| v.as_str()).next());
    let Some(chosen) = chosen else {
        let _ = std::fs::write(&miss, b"");
        return None;
    };

    let icon_url = format!("{ICON_BASE}{}{ICON_SUFFIX}", chosen.replace(':', "/"));
    let svg = https_get(&icon_url)?;
    let Some(png) = svg_to_png(&svg) else {
        let _ = std::fs::write(&miss, b"");
        return None;
    };
    let image = as_image(png.clone())?;
    let _ = std::fs::write(&cache, png);
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encodes_unicode_and_spaces() {
        assert_eq!(
            percent_encode("Visual Studio Code"),
            "Visual%20Studio%20Code"
        );
        assert_eq!(percent_encode("微信"), "%E5%BE%AE%E4%BF%A1");
    }

    #[test]
    fn cache_key_is_stable() {
        assert_eq!(cache_key("WeChat"), cache_key("wechat"));
        assert_ne!(cache_key("WeChat"), cache_key("Chrome"));
    }
}
