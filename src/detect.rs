use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_SAM_FLAGS, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegQueryValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink};
use windows::core::{Interface, PCWSTR, PWSTR};

use crate::model::{AppEntry, Category, Source, canonical_name, dedupe_key, target_exists};
use crate::store::StoreData;

const MAX_SCAN: usize = 1500;

fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .into_owned()
}

fn is_success(code: WIN32_ERROR) -> bool {
    code == WIN32_ERROR(0)
}

fn open_key(root: HKEY, sub: &str, extra: REG_SAM_FLAGS) -> Option<HKEY> {
    let sub = to_wide(sub);
    let mut out = HKEY(std::ptr::null_mut());
    let flags = REG_SAM_FLAGS(KEY_READ.0 | extra.0);
    let code = unsafe { RegOpenKeyExW(root, PCWSTR(sub.as_ptr()), None, flags, &mut out) };
    is_success(code).then_some(out)
}

fn read_string(key: HKEY, name: &str) -> Option<String> {
    let name = to_wide(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    let code = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut len),
        )
    };
    if !is_success(code) || len == 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize / 2 + 1];
    let mut size = len;
    let code = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    is_success(code).then(|| from_wide(&buf))
}

fn read_u32(key: HKEY, name: &str) -> Option<u32> {
    let name = to_wide(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut value = 0u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    let code = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some((&mut value as *mut u32).cast()),
            Some(&mut len),
        )
    };
    is_success(code).then_some(value)
}

fn count_subkeys(key: HKEY) -> u32 {
    let mut count = 0u32;
    let code = unsafe {
        RegQueryInfoKeyW(
            key,
            None,
            None,
            None,
            Some(&mut count),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
    };
    if is_success(code) { count } else { 0 }
}

fn enum_subkey(key: HKEY, index: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let code = unsafe {
        RegEnumKeyExW(
            key,
            index,
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
            None,
            None,
            None,
            None,
        )
    };
    is_success(code).then(|| from_wide(&buf))
}

fn icon_path(icon: &str) -> String {
    icon.trim()
        .trim_matches('"')
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .to_string()
}

fn icon_target(icon: &str) -> String {
    let path = icon_path(icon);
    if path.to_ascii_lowercase().ends_with(".exe") {
        path
    } else {
        String::new()
    }
}

/// Registry uninstall entries and Start Menu folders contain helpers that are
/// not applications. Keep only entries that can stand for a runnable app.
fn is_launch_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ![
        "卸载",
        "uninstall",
        "uninst",
        "remove",
        "删除",
        "repair",
        "修复",
        "update",
        "更新",
        "帮助",
        "help",
        "readme",
        "说明",
        "文档",
        "documentation",
        "feedback",
        "反馈",
        "license",
        "许可",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn is_launch_target(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    !lower.contains("uninst")
        && !lower.contains("unins")
        && !lower.contains("msiexec")
        && !lower.contains("\\package cache\\")
        && !(lower.contains("rundll32") && lower.contains("shell32.dll"))
}

/// Resolve a .lnk target through the Shell COM interface. Returns `None`
/// when the shortcut is not a valid Shell link.
pub fn lnk_target(path: &str) -> Option<String> {
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide = to_wide(path);
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let resolved = from_wide(&buf);
        (!resolved.is_empty()).then_some(resolved)
    }
}

#[derive(Clone)]
struct RawCandidate {
    name: String,
    target: String,
    icon: String,
    detail: String,
    source: Source,
}

fn scan_uninstall(root: HKEY, sub: &str, extra: REG_SAM_FLAGS) -> Vec<RawCandidate> {
    let mut result = Vec::new();
    let Some(key) = open_key(root, sub, extra) else {
        return result;
    };
    let count = count_subkeys(key).min(2000);
    for i in 0..count {
        let Some(child_name) = enum_subkey(key, i) else {
            continue;
        };
        let child_path = format!("{sub}\\{child_name}");
        let Some(child) = open_key(root, &child_path, extra) else {
            continue;
        };
        let name = read_string(child, "DisplayName").unwrap_or_default();
        let system = read_u32(child, "SystemComponent").unwrap_or(0);
        let parent = read_string(child, "ParentKeyName").unwrap_or_default();
        let icon = read_string(child, "DisplayIcon").unwrap_or_default();
        let install = read_string(child, "InstallLocation").unwrap_or_default();
        unsafe {
            let _ = RegCloseKey(child);
        };

        if name.trim().is_empty()
            || system == 1
            || !parent.is_empty()
            || name.to_ascii_lowercase().starts_with("kb")
            || !is_launch_name(&name)
        {
            continue;
        }
        let target = icon_target(&icon);
        if target.is_empty() || !is_launch_target(&target) {
            continue;
        }
        let detail = install.trim().trim_matches('"').to_string();
        result.push(RawCandidate {
            name: name.trim().to_string(),
            icon: icon_path(&icon),
            target,
            detail,
            source: Source::Registry,
        });
        if result.len() >= MAX_SCAN {
            break;
        }
    }
    unsafe {
        let _ = RegCloseKey(key);
    };
    result
}

fn scan_start_menu_dir(dir: &Path, depth: u8, out: &mut Vec<RawCandidate>) {
    if out.len() >= MAX_SCAN || depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_SCAN {
            break;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            let folder = path.file_name().unwrap_or_default().to_string_lossy();
            if folder.eq_ignore_ascii_case("Uninstall") || folder.eq_ignore_ascii_case("Startup") {
                continue;
            }
            scan_start_menu_dir(&path, depth + 1, out);
        } else if kind.is_file() {
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if ext != "lnk" && ext != "exe" {
                continue;
            }
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() || !is_launch_name(&name) {
                continue;
            }
            let detail = path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(RawCandidate {
                name,
                target: path.to_string_lossy().into_owned(),
                icon: path.to_string_lossy().into_owned(),
                detail,
                source: Source::StartMenu,
            });
        }
    }
}

fn scan_start_menu() -> Vec<RawCandidate> {
    let mut result = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join("Microsoft/Windows/Start Menu/Programs"));
    }
    if let Some(programdata) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(programdata).join("Microsoft/Windows/Start Menu/Programs"));
    }
    for root in roots {
        scan_start_menu_dir(&root, 0, &mut result);
    }
    result
}

/// Merge manual + auto-detected entries. Manual entries win; duplicates are
/// collapsed by normalized target (falling back to name) and hidden auto
/// entries are removed.
pub fn detect_entries(data: &StoreData) -> Vec<AppEntry> {
    let mut candidates: Vec<RawCandidate> = data
        .manual
        .iter()
        .map(|m| RawCandidate {
            name: m.name.clone(),
            target: m.target.clone(),
            icon: m.target.clone(),
            detail: String::new(),
            source: Source::Manual,
        })
        .collect();

    const UNINSTALL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    candidates.extend(scan_uninstall(
        HKEY_LOCAL_MACHINE,
        UNINSTALL,
        KEY_WOW64_64KEY,
    ));
    candidates.extend(scan_uninstall(
        HKEY_LOCAL_MACHINE,
        UNINSTALL,
        KEY_WOW64_32KEY,
    ));
    candidates.extend(scan_uninstall(
        HKEY_CURRENT_USER,
        UNINSTALL,
        REG_SAM_FLAGS::default(),
    ));
    candidates.extend(scan_start_menu());

    let hidden: HashSet<&str> = data.hidden_auto.iter().map(String::as_str).collect();
    // Shortcut resolution uses Shell COM. If COM is already initialised on
    // this thread, ignore the mode mismatch and leave it untouched.
    let com_owned = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let mut seen = HashSet::new();
    let mut seen_names = HashSet::new();
    let mut result: Vec<AppEntry> = Vec::new();
    for candidate in candidates {
        let resolved = lnk_target(&candidate.target);
        if candidate.source != Source::Manual {
            if let Some(target) = resolved.as_deref() {
                if !is_launch_target(target) {
                    continue;
                }
            } else if !is_launch_target(&candidate.target) {
                continue;
            }
        }
        let identity = resolved.as_deref().unwrap_or(&candidate.target);
        // Two different executable paths can still represent the same program
        // (versioned install dir vs. Start Menu alias, x86/x64 pair, etc.).
        // Collapse by canonical name; manual entries come first and win.
        if !seen_names.insert(canonical_name(&candidate.name)) {
            continue;
        }
        let key = dedupe_key(&candidate.name, identity);
        if !seen.insert(key.clone()) {
            continue;
        }
        let id = format!("{}:{}", candidate.source.label(), key);
        if candidate.source != Source::Manual && hidden.contains(id.as_str()) {
            continue;
        }
        let exists = target_exists(&candidate.target)
            && resolved.as_deref().map(target_exists).unwrap_or(true);
        let category = Category::classify(&candidate.name, &candidate.target);
        let icon = if candidate.icon.is_empty() {
            identity.to_string()
        } else {
            candidate.icon
        };
        result.push(AppEntry {
            id,
            name: candidate.name,
            target: candidate.target,
            icon,
            detail: candidate.detail,
            source: candidate.source,
            category,
            exists,
        });
    }
    if com_owned {
        unsafe { CoUninitialize() };
    }
    result.sort_by_key(|entry| entry.name.to_lowercase());
    if !data.order.is_empty() {
        let mut positions = std::collections::HashMap::with_capacity(data.order.len());
        for (index, id) in data.order.iter().enumerate() {
            positions.insert(id.as_str(), index);
        }
        result.sort_by_key(|entry| {
            positions
                .get(entry.id.as_str())
                .copied()
                .unwrap_or(usize::MAX - 1)
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_keeps_exe_drops_index() {
        assert_eq!(
            icon_target("\"C:\\Program Files\\App\\app.exe\",0"),
            "C:\\Program Files\\App\\app.exe"
        );
        assert!(icon_target("C:\\App\\icon.ico,0").is_empty());
    }

    #[test]
    fn only_launch_shortcuts_pass_filters() {
        assert!(is_launch_name("Google Chrome"));
        assert!(!is_launch_name("卸载 Google Chrome"));
        assert!(!is_launch_name("Uninstall Helper"));
        assert!(is_launch_target("C:\\Program Files\\App\\app.exe"));
        assert!(!is_launch_target("C:\\App\\unins000.exe"));
        assert!(!is_launch_target("MsiExec.exe /I{1234}"));
    }
}
