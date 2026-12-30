use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Manual,
    Registry,
    StartMenu,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Manual => "手动",
            Source::Registry => "注册表",
            Source::StartMenu => "开始菜单",
        }
    }
}

/// Path segments that carry no product identity. Without filtering these,
/// every Start Menu shortcut under `...\Windows\Start Menu\Programs\...`
/// would be misclassified as a system tool.
fn is_generic_path_segment(segment: &str) -> bool {
    let s = segment.trim().trim_matches('"').to_ascii_lowercase();
    s.is_empty()
        || s.ends_with(':')
        || matches!(
            s.as_str(),
            "windows"
                | "start menu"
                | "programs"
                | "program files"
                | "program files (x86)"
                | "appdata"
                | "roaming"
                | "local"
                | "local settings"
                | "microsoft"
                | "common files"
                | "desktop"
                | "public"
                | "users"
                | "admin"
                | "application data"
                | "all users"
                | "temp"
                | "system32"
                | "syswow64"
                | "programdata"
                | "application"
        )
}

/// Display categories. Order is the presentation order in the toolbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Category {
    Office,
    Internet,
    Development,
    Media,
    Games,
    System,
    Other,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Office,
        Category::Internet,
        Category::Development,
        Category::Media,
        Category::Games,
        Category::System,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Office => "办公文档",
            Category::Internet => "网络通讯",
            Category::Development => "开发编程",
            Category::Media => "影音创意",
            Category::Games => "游戏娱乐",
            Category::System => "系统工具",
            Category::Other => "其他应用",
        }
    }

    /// Single-glyph marker. All categories use the same tile shape and font,
    /// so the glyph plus the group label forms one consistent visual language.
    pub fn glyph(self) -> &'static str {
        match self {
            Category::Office => "▤",
            Category::Internet => "◎",
            Category::Development => "⌨",
            Category::Media => "▶",
            Category::Games => "◆",
            Category::System => "⚙",
            Category::Other => "▫",
        }
    }

    /// Classify by software name and executable path. Deterministic and
    /// offline: no registry or network access, so it is unit-testable.
    pub fn classify(name: &str, target: &str) -> Category {
        let mut text = String::with_capacity(name.len() + target.len() + 1);
        text.push_str(&name.to_ascii_lowercase());
        text.push(' ');
        for segment in target.split(['\\', '/']) {
            if !is_generic_path_segment(segment) {
                text.push_str(&segment.trim().trim_matches('"').to_ascii_lowercase());
                text.push(' ');
            }
        }

        const RULES: &[(Category, &[&str])] = &[
            (
                Category::Games,
                &[
                    "steam",
                    "epic games",
                    "epic launcher",
                    "origin",
                    "ubisoft",
                    "battle.net",
                    "minecraft",
                    "riot",
                    "gog galaxy",
                    "playstation",
                    "xbox",
                    "game",
                    "游戏",
                ],
            ),
            (
                Category::Development,
                &[
                    "visual studio",
                    "vscode",
                    "code.exe",
                    "git",
                    "github",
                    "gitlab",
                    "jetbrains",
                    "intellij",
                    "pycharm",
                    "webstorm",
                    "goland",
                    "android studio",
                    "terminal",
                    "powershell",
                    "python",
                    "node.js",
                    "npm",
                    "rust",
                    "docker",
                    "xampp",
                    "wamp",
                    "postman",
                    "cmake",
                    "mingw",
                    "数据库",
                    "编程",
                    "开发",
                ],
            ),
            (
                Category::Internet,
                &[
                    "chrome",
                    "microsoft edge",
                    "msedge",
                    "firefox",
                    "opera",
                    "brave",
                    "browser",
                    "浏览器",
                    "wechat",
                    "微信",
                    "qq",
                    "discord",
                    "slack",
                    "zoom",
                    "teams",
                    "telegram",
                    "skype",
                    "outlook",
                    "internet",
                    "网络",
                    "通讯",
                ],
            ),
            (
                Category::Office,
                &[
                    "office",
                    "word",
                    "excel",
                    "powerpoint",
                    "ppt",
                    "wps",
                    "pdf",
                    "notepad",
                    "onenote",
                    "libreoffice",
                    "typora",
                    "obsidian",
                    "acrobat",
                    "markdown",
                    "文档",
                    "笔记",
                    "表格",
                    "写字板",
                ],
            ),
            (
                Category::Media,
                &[
                    "photoshop",
                    "illustrator",
                    "premiere",
                    "after effects",
                    "lightroom",
                    "vlc",
                    "media player",
                    "spotify",
                    "itunes",
                    "audacity",
                    "blender",
                    "obs studio",
                    "adobe",
                    "music",
                    "video",
                    "解码",
                    "播放",
                    "音乐",
                    "视频",
                    "图片",
                    "剪辑",
                    "影音",
                    "设计",
                ],
            ),
            (
                Category::System,
                &[
                    "windows",
                    "system",
                    "control panel",
                    "设置",
                    "驱动",
                    "清理",
                    "压缩",
                    "winrar",
                    "7-zip",
                    "7zip",
                    "disk",
                    "task manager",
                    "regedit",
                    "系统",
                    "设备",
                ],
            ),
        ];

        for (category, keywords) in RULES {
            if keywords.iter().any(|key| text.contains(key)) {
                return *category;
            }
        }
        Category::Other
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ManualEntry {
    pub id: String,
    pub name: String,
    pub target: String,
    pub created_at: u64,
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub target: String,
    pub icon: String,
    pub detail: String,
    pub source: Source,
    pub category: Category,
    pub exists: bool,
}

pub fn target_exists(target: &str) -> bool {
    let unquoted = target.trim().trim_matches('"');
    !unquoted.is_empty() && std::path::Path::new(unquoted).exists()
}

/// Normalize a path for duplicate detection. Environment variables are
/// expanded, separators unified, 8.3-independent long paths preserved.
pub fn normalize_path(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('"').replace('/', "\\");
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        s = rest.to_string();
    }
    if s.contains('%') {
        for key in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "SystemRoot",
        ] {
            if let Ok(value) = std::env::var(key) {
                s = s.replace(&format!("%{key}%"), &value);
            }
        }
    }
    s.trim_end_matches('\\').to_lowercase()
}

/// Remove version numbers, architecture/locale qualifiers and parenthesized
/// disambiguators so the same program under different labels collapses.
pub fn canonical_name(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    // Drop parenthesized qualifiers such as (x86), (x64), (User), (2), (zh-cn).
    loop {
        let start = s.find('(');
        let end = s.find(')');
        if let (Some(a), Some(b)) = (start, end)
            && b > a
        {
            s = format!("{}{}", &s[..a], &s[b + 1..]);
            continue;
        }
        break;
    }
    // Remove "version X.Y.Z" and standalone dotted versions (e.g. "1.18.31", "20260826").
    let mut out = String::with_capacity(s.len());
    let mut skip_word = false;
    for token in s.split_whitespace() {
        let clean: String = token
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '+' || *c == '#' || *c == '.')
            .collect();
        let lower = clean.to_lowercase();
        if lower == "version" || lower == "v" {
            skip_word = true;
            continue;
        }
        if skip_word {
            skip_word = false;
            continue;
        }
        if is_version_token(&lower) || is_arch_token(&lower) {
            continue;
        }
        out.push_str(&clean);
    }
    // Architecture suffixes may be glued to a brand name ("PowerToys x64"
    // canonicalizes to "powertoysx64" once tokens are concatenated).
    for suffix in ["x64", "x86", "arm64", "win64", "win32", "64bit", "32bit"] {
        if out.len() > suffix.len() && out.ends_with(suffix) {
            out.truncate(out.len() - suffix.len());
            break;
        }
    }
    out
}

fn is_arch_token(token: &str) -> bool {
    matches!(
        token,
        "x64"
            | "x86"
            | "x32"
            | "arm64"
            | "amd64"
            | "win64"
            | "win32"
            | "64bit"
            | "32bit"
            | "64-bit"
            | "32-bit"
            | "wow"
            | "wow64"
            | "ia32"
    )
}

fn is_version_token(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let digits = token.chars().filter(|c| c.is_ascii_digit()).count();
    let dots = token.chars().filter(|c| *c == '.').count();
    digits > 0 && (dots >= 1 || (digits >= 4))
}

/// Canonical target for duplicate detection: normalized path with versioned
/// install directories flattened (e.g. `Application\155.0.4268.0\msedge.exe`
/// becomes `Application\msedge.exe`).
pub fn canonical_target(target: &str) -> String {
    let normalized = normalize_path(target);
    let parts: Vec<&str> = normalized.split('\\').filter(|p| !p.is_empty()).collect();
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    let last = parts.len().saturating_sub(1);
    for (index, part) in parts.iter().enumerate() {
        if index == last {
            out.push(canonical_file_name(part));
            continue;
        }
        if is_version_token(part) {
            continue;
        }
        out.push((*part).to_string());
    }
    out.join("\\")
}

/// Canonicalize the file-name segment of a path.
///
/// The dot in an extension is not a version separator: `360清理优化.lnk` and
/// `Adobe Photoshop 2025.lnk` are distinct applications, and treating their
/// names as version tokens would collapse them onto the parent directory.
/// A file whose stem is purely numeric (`155.0.4268.0.msi`) is still a
/// version-named artifact and is reduced to its stem.
fn canonical_file_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, _ext)) if !stem.is_empty() && is_pure_version(stem) => stem.to_string(),
        _ => name.to_string(),
    }
}

/// True when the token consists only of digits and dots, e.g. `1.18.31`.
fn is_pure_version(token: &str) -> bool {
    !token.is_empty()
        && token.chars().all(|c| c.is_ascii_digit() || c == '.')
        && token.chars().any(|c| c.is_ascii_digit())
}

/// Identity used to collapse the same program seen in registry + Start Menu.
pub fn dedupe_key(name: &str, target: &str) -> String {
    let target = canonical_target(target);
    if !target.is_empty() {
        return format!("p:{target}");
    }
    format!("n:{}", canonical_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupe_key_uses_target_path() {
        let a = dedupe_key("Chrome", "C:\\Program Files\\Google\\Chrome\\chrome.exe");
        let b = dedupe_key(
            "Google Chrome",
            "c:/program files/google/chrome/chrome.exe\\",
        );
        assert_eq!(a, b);
    }

    #[test]
    fn dedupe_key_falls_back_to_name() {
        assert_eq!(dedupe_key("Notepad++", ""), dedupe_key("notepad++", ""));
    }

    #[test]
    fn canonical_name_strips_qualifiers_and_versions() {
        assert_eq!(
            canonical_name("PowerToys (Preview) x64"),
            canonical_name("PowerToys (Preview)")
        );
        assert_eq!(
            canonical_name("Windows PowerShell (x86)"),
            canonical_name("Windows PowerShell")
        );
        assert_eq!(
            canonical_name("完美解码 20260826"),
            canonical_name("完美解码")
        );
        assert_eq!(
            canonical_name("OpenCode 1.18.31"),
            canonical_name("OpenCode 2.0.0")
        );
        assert_eq!(
            canonical_name("Application Verifier (WOW)"),
            canonical_name("Application Verifier (X64)")
        );
        assert_eq!(
            canonical_name("ODBC Data Sources (32-bit)"),
            canonical_name("ODBC Data Sources (64-bit)")
        );
    }

    #[test]
    fn canonical_target_flattens_versioned_directories() {
        assert_eq!(
            canonical_target(
                "C:\\Program Files (x86)\\Microsoft\\Edge Dev\\Application\\155.0.4268.0\\msedge.exe"
            ),
            canonical_target(
                "C:\\Program Files (x86)\\Microsoft\\Edge Dev\\Application\\msedge.exe"
            )
        );
    }

    #[test]
    fn canonical_target_keeps_file_names_that_contain_digits() {
        // A shortcut name that happens to contain digits must not be mistaken
        // for a version segment and dropped.
        assert_ne!(
            canonical_target("C:\\ProgramData\\Start Menu\\Programs\\360清理优化.lnk"),
            canonical_target("C:\\ProgramData\\Start Menu\\Programs\\Adobe Photoshop 2025.lnk")
        );
        assert_eq!(
            canonical_target("C:\\ProgramData\\Start Menu\\Programs\\360清理优化.lnk"),
            "c:\\programdata\\start menu\\programs\\360清理优化.lnk"
        );
    }

    #[test]
    fn canonical_target_drops_version_named_files() {
        assert_eq!(
            canonical_target("C:\\Temp\\155.0.4268.0.msi"),
            "c:\\temp\\155.0.4268.0"
        );
    }

    #[test]
    fn target_exists_rejects_missing() {
        assert!(!target_exists(""));
        assert!(!target_exists("C:\\__mwtoolbox_missing__\\app.exe"));
    }

    #[test]
    fn classify_common_software() {
        assert_eq!(
            Category::classify(
                "Google Chrome",
                "C:\\Program Files\\Google\\Chrome\\chrome.exe"
            ),
            Category::Internet
        );
        assert_eq!(
            Category::classify(
                "Visual Studio Code",
                "C:\\Program Files\\Microsoft VS Code\\Code.exe"
            ),
            Category::Development
        );
        assert_eq!(
            Category::classify(
                "Microsoft Word",
                "C:\\Program Files\\Microsoft Office\\WINWORD.EXE"
            ),
            Category::Office
        );
        assert_eq!(
            Category::classify("Steam", "D:\\Games\\steam.exe"),
            Category::Games
        );
        assert_eq!(
            Category::classify("Adobe Photoshop", "C:\\Program Files\\Adobe\\Photoshop.exe"),
            Category::Media
        );
        assert_eq!(
            Category::classify("7-Zip", "C:\\Program Files\\7-Zip\\7z.exe"),
            Category::System
        );
        assert_eq!(
            Category::classify("Acme Unknown", "C:\\Acme\\acme.exe"),
            Category::Other
        );
    }

    #[test]
    fn classify_is_case_and_path_insensitive() {
        let a = Category::classify("微信", "C:\\Program Files (x86)\\Tencent\\WeChat.exe");
        let b = Category::classify("WECHAT", "c:/program files (x86)/tencent/wechat.exe");
        assert_eq!(a, Category::Internet);
        assert_eq!(a, b);
    }

    #[test]
    fn classify_ignores_generic_start_menu_path() {
        let zcode =
            "C:\\Users\\Admin\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\ZCode";
        assert_eq!(Category::classify("ZCode", zcode), Category::Other);
        let excel = "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Excel";
        assert_eq!(Category::classify("Excel", excel), Category::Office);
        assert_eq!(
            Category::classify("完美解码", "C:\\ProgramData\\PureCodec\\PurePlayer.exe"),
            Category::Media
        );
    }
}
