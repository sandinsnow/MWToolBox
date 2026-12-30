use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyView, App, AppContext, Context, Div, FocusHandle, Focusable, FontWeight, Image,
    InteractiveElement, MouseButton, Render, SharedString, StatefulInteractiveElement, StyledImage,
    Window, actions, div, img, prelude::*, px, rgb, rgba,
};

use crate::detect::detect_entries;
use crate::launch::launch;
use crate::model::{AppEntry, Category, ManualEntry, Source};
use crate::native_icon;
use crate::online_icon;
use crate::store::{self, StoreData};
use crate::text_input::SearchInput;
use crate::window_ctrl;

actions!(mw_app, [Confirm, Cancel]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Manual,
    Auto,
}

impl Filter {
    fn next(self) -> Self {
        match self {
            Filter::All => Filter::Manual,
            Filter::Manual => Filter::Auto,
            Filter::Auto => Filter::All,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Filter::All => "全部",
            Filter::Manual => "手动",
            Filter::Auto => "自动",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Theme {
    Dark,
    Light,
    Sepia,
}

impl Theme {
    fn from_id(id: &str) -> Self {
        match id {
            "light" => Theme::Light,
            "sepia" => Theme::Sepia,
            _ => Theme::Dark,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::Sepia => "sepia",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Theme::Dark => "深色",
            Theme::Light => "浅色",
            Theme::Sepia => "护眼",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Theme::Dark => "☾",
            Theme::Light => "☀",
            Theme::Sepia => "◐",
        }
    }

    fn palette(self) -> Palette {
        match self {
            Theme::Dark => Palette {
                bg: 0x0d111c,
                surface: 0x141c2c,
                cell_hover: 0xffffff0a,
                border: 0x24304a,
                text: 0xeaf0fb,
                text_muted: 0x9caac6,
                text_dim: 0x6d7d9a,
                accent: 0x2f9e6b,
                accent_hover: 0x38b57c,
                btn: 0x1a2437,
                btn_hover: 0x26344f,
                btn_border: 0x273450,
                btn_text: 0xc6d3ea,
                overlay: 0x000000aa,
                missing: 0xff8a99,
                missing_bg: 0x7f3b4618,
                missing_border: 0x6d3540,
                manual: 0x6dd6a0,
                manual_bg: 0x2f9e6b33,
                tile_alpha: 0x30,
                category: [
                    0x6ea8ff, 0x4fd0e0, 0xb495ff, 0xff8fc4, 0xffb95e, 0x9fc4e0, 0xa9b8d0,
                ],
            },
            Theme::Light => Palette {
                bg: 0xf4f6fb,
                surface: 0xffffff,
                cell_hover: 0x00000008,
                border: 0xd9e1ef,
                text: 0x1a2436,
                text_muted: 0x53627d,
                text_dim: 0x7b8aa4,
                accent: 0x23865c,
                accent_hover: 0x1b704c,
                btn: 0xe9eef7,
                btn_hover: 0xdbe4f3,
                btn_border: 0xcbd6e8,
                btn_text: 0x2c3b55,
                overlay: 0x1b2430aa,
                missing: 0xc23a4c,
                missing_bg: 0xffd9de66,
                missing_border: 0xe8aab4,
                manual: 0x1f8a5a,
                manual_bg: 0x2f9e6b22,
                tile_alpha: 0x18,
                category: [
                    0x2f6fe0, 0x0f8ea3, 0x7a4fd0, 0xc04485, 0xc47a14, 0x4d7296, 0x6b7a92,
                ],
            },
            Theme::Sepia => Palette {
                bg: 0xece8dd,
                surface: 0xf7f3ea,
                cell_hover: 0x00000008,
                border: 0xd8d0be,
                text: 0x2a2924,
                text_muted: 0x615d51,
                text_dim: 0x898375,
                accent: 0x3d7a5a,
                accent_hover: 0x2f6549,
                btn: 0xe4ddcd,
                btn_hover: 0xd8cfbb,
                btn_border: 0xc9c0ac,
                btn_text: 0x3c382f,
                overlay: 0x2a241baa,
                missing: 0xa93f43,
                missing_bg: 0xe6b8b866,
                missing_border: 0xd7a6a6,
                manual: 0x3d7a5a,
                manual_bg: 0x3d7a5a22,
                tile_alpha: 0x1c,
                category: [
                    0x3a6ea5, 0x2b807d, 0x7155a5, 0xa85a7a, 0xa9742e, 0x6b7a5a, 0x7d765f,
                ],
            },
        }
    }
}

/// All colors used by the UI. RGB values are 0xRRGGBB; values with alpha
/// are 0xRRGGBBAA and are passed through `rgba`.
#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    surface: u32,
    cell_hover: u32,
    border: u32,
    text: u32,
    text_muted: u32,
    text_dim: u32,
    accent: u32,
    accent_hover: u32,
    btn: u32,
    btn_hover: u32,
    btn_border: u32,
    btn_text: u32,
    overlay: u32,
    missing: u32,
    missing_bg: u32,
    missing_border: u32,
    manual: u32,
    manual_bg: u32,
    tile_alpha: u32,
    category: [u32; 7],
}

pub struct ToolboxView {
    data: StoreData,
    entries: Vec<AppEntry>,
    query: String,
    search: gpui::Entity<SearchInput>,
    name_input: gpui::Entity<SearchInput>,
    path_input: gpui::Entity<SearchInput>,
    filter: Filter,
    theme: Theme,
    theme_open: bool,
    hide_missing: bool,
    show_add: bool,
    hovered: Option<String>,
    title_drag_origin: Option<(i32, i32)>,
    last_title_click: Option<(Instant, i32, i32)>,
    drag_from: Option<String>,
    drag_to: Option<String>,
    icons: HashMap<String, Arc<Image>>,
    status: SharedString,
    focus_handle: FocusHandle,
}

/// Full-name popup displayed on hover when a tile name is truncated.
struct NameTooltip {
    name: SharedString,
    bg: u32,
    border: u32,
    text: u32,
}

impl Render for NameTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(240.))
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(self.border))
            .bg(rgb(self.bg))
            .text_size(px(12.))
            .font_family("Segoe UI")
            .text_color(rgb(self.text))
            .child(self.name.clone())
    }
}

impl ToolboxView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let data = store::load();
        let entries = detect_entries(&data);
        let theme = Theme::from_id(&data.theme);
        let p = theme.palette();
        let search = cx.new(|cx| {
            SearchInput::new("搜索应用名称…", cx).with_theme(
                p.btn,
                p.btn_border,
                p.text,
                p.text_muted,
            )
        });
        let name_input = cx.new(|cx| {
            SearchInput::new("名称，如：微信", cx).with_theme(
                p.btn,
                p.btn_border,
                p.text,
                p.text_muted,
            )
        });
        let path_input = cx.new(|cx| {
            SearchInput::new("路径，如：C:\\Program Files\\App\\app.exe", cx).with_theme(
                p.btn,
                p.btn_border,
                p.text,
                p.text_muted,
            )
        });

        cx.observe(&search, |this, _, cx| {
            this.query = this.search.read(cx).text();
            cx.notify();
        })
        .detach();

        let mut view = Self {
            data,
            entries,
            query: String::new(),
            search,
            name_input,
            path_input,
            filter: Filter::All,
            theme,
            theme_open: false,
            hide_missing: false,
            show_add: false,
            hovered: None,
            title_drag_origin: None,
            last_title_click: None,
            drag_from: None,
            drag_to: None,
            icons: HashMap::new(),
            status: "点击图标启动 · 路径仅保存在本地配置".into(),
            focus_handle: cx.focus_handle(),
        };
        view.load_icons(cx);
        view
    }

    /// Load native icons first; for entries where Windows cannot resolve an
    /// icon, fetch a brand icon online in the background and update the view.
    fn load_icons(&mut self, cx: &mut Context<Self>) {
        let mut missing = Vec::new();
        self.icons = self
            .entries
            .iter()
            .filter_map(|entry| match native_icon::load(&entry.icon) {
                Some(image) => Some((entry.id.clone(), image)),
                None => {
                    missing.push((entry.id.clone(), entry.name.clone()));
                    None
                }
            })
            .collect();
        for (id, name) in missing {
            cx.spawn(
                async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                    let image = cx
                        .background_executor()
                        .spawn(async move { online_icon::fetch(&name) })
                        .await;
                    if let Some(image) = image {
                        this.update(cx, |view, cx| {
                            view.icons.insert(id, image);
                            cx.notify();
                        })
                        .ok();
                    }
                },
            )
            .detach();
        }
    }

    fn filtered(&self) -> Vec<AppEntry> {
        let terms: Vec<String> = self
            .query
            .split_whitespace()
            .map(|s| s.to_lowercase())
            .collect();
        self.entries
            .iter()
            .filter(|entry| match self.filter {
                Filter::All => true,
                Filter::Manual => entry.source == Source::Manual,
                Filter::Auto => entry.source != Source::Manual,
            })
            .filter(|entry| !(self.hide_missing && !entry.exists))
            .filter(|entry| {
                let hay = format!(
                    "{} {} {}",
                    entry.name.to_lowercase(),
                    entry.detail.to_lowercase(),
                    entry.target.to_lowercase()
                );
                terms.iter().all(|term| hay.contains(term))
            })
            .cloned()
            .collect()
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.entries = detect_entries(&self.data);
        self.data
            .order
            .retain(|id| self.entries.iter().any(|entry| entry.id == *id));
        self.load_icons(cx);
        cx.notify();
    }

    /// Record a potential title-bar drag. Entering the native caption drag
    /// loop only after the cursor actually moves keeps double-click detection
    /// intact (a modal loop on mouse-down can swallow the second click).
    fn title_press(&mut self, _: &gpui::MouseDownEvent, window: &Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let pos = window_ctrl::cursor_pos();
        // Own double-click detection: GPUI's shared ClickState can be perturbed
        // by native caption messages on a borderless maximized window.
        let is_double = match (self.last_title_click, pos) {
            (Some((last, x0, y0)), Some((x, y))) => {
                now.duration_since(last) < Duration::from_millis(500)
                    && (x - x0).abs() <= 8
                    && (y - y0).abs() <= 8
            }
            _ => false,
        };
        if is_double {
            self.last_title_click = None;
            self.title_drag_origin = None;
            window_ctrl::toggle_maximize(window);
        } else {
            self.last_title_click = pos.map(|(x, y)| (now, x, y));
            self.title_drag_origin = pos;
        }
        cx.notify();
    }

    fn title_move(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(origin) = self.title_drag_origin else {
            return;
        };
        let Some(current) = window_ctrl::cursor_pos() else {
            return;
        };
        if (current.0 - origin.0).abs() + (current.1 - origin.1).abs() >= 3 {
            self.title_drag_origin = None;
            window_ctrl::begin_move(window);
            cx.notify();
        }
    }

    fn title_release(&mut self, cx: &mut Context<Self>) {
        if self.title_drag_origin.take().is_some() {
            cx.notify();
        }
    }

    fn begin_drag(&mut self, id: String, cx: &mut Context<Self>) {
        self.drag_from = Some(id);
        self.drag_to = None;
        cx.notify();
    }

    fn drag_over(&mut self, id: String, cx: &mut Context<Self>) {
        if self.drag_from.is_none() {
            return;
        }
        if self.drag_to.as_deref() != Some(id.as_str()) {
            self.drag_to = Some(id);
            cx.notify();
        }
    }

    fn end_drag(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(from) = self.drag_from.take() else {
            return;
        };
        let to = self.drag_to.take().unwrap_or(id);
        if from != to {
            self.reorder(&from, &to, cx);
        } else {
            cx.notify();
        }
    }

    /// Move a tile within its category and persist the order.
    fn reorder(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        // Cross-category moves cannot change visual position because tiles are
        // rendered in fixed category groups; reject them instead of pretending
        // the drag succeeded.
        let from_category = self
            .entries
            .iter()
            .find(|entry| entry.id == from)
            .map(|entry| entry.category);
        let to_category = self
            .entries
            .iter()
            .find(|entry| entry.id == to)
            .map(|entry| entry.category);
        if from_category.is_none() || from_category != to_category {
            self.set_status("仅支持同一分类内拖动排序。", cx);
            return;
        }
        let Some(source) = self.entries.iter().position(|entry| entry.id == from) else {
            return;
        };
        let Some(target) = self.entries.iter().position(|entry| entry.id == to) else {
            return;
        };
        let entry = self.entries.remove(source);
        self.entries.insert(target, entry);
        self.data.order = self.entries.iter().map(|entry| entry.id.clone()).collect();
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("排序已更新，保存失败：{error}"), cx);
        } else {
            self.set_status(format!("已移动：{}", self.entries[target].name), cx);
        }
        cx.notify();
    }

    fn set_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = text.into();
        cx.notify();
    }

    fn select_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.theme_open = false;
        self.data.theme = theme.id().to_string();
        let p = theme.palette();
        self.search.update(cx, |input, cx| {
            input.set_theme(p.btn, p.btn_border, p.text, p.text_muted, cx)
        });
        self.name_input.update(cx, |input, cx| {
            input.set_theme(p.btn, p.btn_border, p.text, p.text_muted, cx)
        });
        self.path_input.update(cx, |input, cx| {
            input.set_theme(p.btn, p.btn_border, p.text, p.text_muted, cx)
        });
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("主题已切换，偏好保存失败：{error}"), cx);
        } else {
            self.set_status(format!("主题：{}", theme.label()), cx);
        }
        cx.notify();
    }

    fn launch_id(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        if !entry.exists {
            self.set_status(format!("目标不存在，无法启动：{}", entry.name), cx);
            return;
        }
        match launch(&entry.target) {
            Ok(()) => self.set_status(format!("已启动：{}", entry.name), cx),
            Err(error) => self.set_status(error, cx),
        }
    }

    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.show_add {
            self.submit_add(cx);
            return;
        }
        if let Some(first) = self.filtered().first() {
            let id = first.id.clone();
            self.launch_id(&id, cx);
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.show_add {
            self.show_add = false;
            self.name_input.update(cx, |input, cx| input.clear(cx));
            self.path_input.update(cx, |input, cx| input.clear(cx));
            cx.notify();
            return;
        }
        if self.theme_open {
            self.theme_open = false;
            cx.notify();
        }
    }

    fn open_add(&mut self, cx: &mut Context<Self>) {
        self.show_add = true;
        self.name_input.update(cx, |input, cx| input.clear(cx));
        self.path_input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn submit_add(&mut self, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).text().trim().to_string();
        let target = self.path_input.read(cx).text().trim().to_string();
        if name.is_empty() || target.is_empty() {
            self.set_status("名称和目标路径都不能为空。", cx);
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        self.data.manual.push(ManualEntry {
            id: format!("manual-{now}"),
            name: name.clone(),
            target,
            created_at: now,
        });
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("保存失败：{error}"), cx);
            return;
        }
        self.show_add = false;
        self.name_input.update(cx, |input, cx| input.clear(cx));
        self.path_input.update(cx, |input, cx| input.clear(cx));
        self.refresh(cx);
        self.set_status(format!("已添加：{name}"), cx);
    }

    fn remove_manual(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.data.manual.len();
        self.data.manual.retain(|entry| entry.id != id);
        if self.data.manual.len() == before {
            return;
        }
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("删除保存失败：{error}"), cx);
            return;
        }
        self.refresh(cx);
        self.set_status("已删除手动项。", cx);
    }

    fn hide_auto(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.data.hidden_auto.iter().any(|item| item == id) {
            self.data.hidden_auto.push(id.to_string());
        }
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("隐藏保存失败：{error}"), cx);
            return;
        }
        self.refresh(cx);
        self.set_status("已隐藏该自动检测项（可在顶栏恢复）。", cx);
    }

    fn restore_hidden(&mut self, cx: &mut Context<Self>) {
        let count = self.data.hidden_auto.len();
        self.data.hidden_auto.clear();
        if let Err(error) = store::save(&self.data) {
            self.set_status(format!("恢复保存失败：{error}"), cx);
            return;
        }
        self.refresh(cx);
        self.set_status(format!("已恢复 {count} 个隐藏项。"), cx);
    }
}

fn category_index(category: Category) -> usize {
    match category {
        Category::Office => 0,
        Category::Internet => 1,
        Category::Development => 2,
        Category::Media => 3,
        Category::Games => 4,
        Category::System => 5,
        Category::Other => 6,
    }
}

/// Desktop-style icon glyph: first Chinese character, or up to two Latin
/// initials. Keeps every icon recognizable without using file paths.
fn icon_glyph(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "?".to_string();
    }
    let first = trimmed.chars().next().unwrap();
    if first.is_ascii_alphabetic() {
        let initials: String = trimmed
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .filter(|ch| ch.is_ascii_alphabetic())
            .take(2)
            .collect();
        if initials.is_empty() {
            first.to_ascii_uppercase().to_string()
        } else {
            initials.to_uppercase()
        }
    } else {
        first.to_string()
    }
}

/// Group marker: identical tile shape, font and tint rule across categories;
/// only the glyph and the theme's accent color differ.
fn category_tile(category: Category, size: f32, p: Palette) -> impl IntoElement {
    let color = p.category[category_index(category)];
    div()
        .w(px(size))
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(rgba((color << 8) | p.tile_alpha))
        .font_family("Segoe UI Symbol")
        .text_size(px(size * 0.58))
        .text_color(rgb(color))
        .child(category.glyph())
}

fn app_tile(p: Palette) -> impl IntoElement {
    div()
        .w(px(26.))
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(rgba((p.accent << 8) | 0x33))
        .font_family("Segoe UI Symbol")
        .text_size(px(15.))
        .text_color(rgb(p.accent))
        .child("▦")
}

fn group_header(category: Category, count: usize, p: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .pt_3()
        .pb_2()
        .child(category_tile(category, 24., p))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.text))
                .child(category.label()),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(p.text_dim))
                .child(format!("{count}")),
        )
}

fn theme_item(
    id: &'static str,
    theme: Theme,
    selected: Theme,
    p: Palette,
    cx: &mut Context<ToolboxView>,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(28.))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .rounded_sm()
        .text_size(px(12.))
        .text_color(if theme == selected {
            rgb(p.accent)
        } else {
            rgb(p.text)
        })
        .cursor_pointer()
        .hover(|style| style.bg(rgb(p.btn_hover)))
        .on_click(cx.listener(move |this, _, _, cx| this.select_theme(theme, cx)))
        .child(if theme == selected { "●" } else { "○" })
        .child(format!("{} {}", theme.glyph(), theme.label()))
}

/// Prefix ellipsis measured with the active UI font so the label always fits
/// on one line inside a 96 px tile column.
fn single_line_label(name: &str, window: &Window, cx: &Context<ToolboxView>) -> String {
    let font = window.text_style().font();
    let mut wrapper = cx.text_system().line_wrapper(font, px(12.));
    let mut runs = Vec::new();
    wrapper
        .truncate_line(name.to_string().into(), px(88.), "…", &mut runs)
        .to_string()
}

/// 网格单元格的交互状态。合并成一个结构体，避免 `app_grid_item` 参数过多。
#[derive(Clone, Copy, Default)]
struct ItemState {
    hovered: bool,
    dragging: bool,
    drop_target: bool,
}

fn app_grid_item(
    entry: &AppEntry,
    label: &str,
    icon: Option<&Arc<Image>>,
    state: ItemState,
    p: Palette,
    cx: &mut Context<ToolboxView>,
) -> impl IntoElement {
    let id = entry.id.clone();
    let remove_id = id.clone();
    let hide_id = id.clone();
    let hover_id = id.clone();
    let down_id = id.clone();
    let move_id = id.clone();
    let up_id = id.clone();
    let up_out_id = id.clone();
    let launch_id = id.clone();
    let action_id = id.clone();
    let missing = !entry.exists;
    let manual = entry.source == Source::Manual;
    let color = p.category[category_index(entry.category)];
    let glyph = icon_glyph(&entry.name);
    let glyph_size = if glyph.chars().count() > 1 { 18. } else { 23. };
    let visual = if let Some(image) = icon {
        img(image.clone())
            .w(px(42.))
            .h(px(42.))
            .object_fit(gpui::ObjectFit::Contain)
            .into_any_element()
    } else {
        div()
            .text_size(px(glyph_size))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if missing { rgb(p.missing) } else { rgb(color) })
            .child(glyph)
            .into_any_element()
    };

    div()
        .w(px(100.))
        .h(px(98.))
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(if state.drop_target {
            rgb(p.accent)
        } else if state.dragging {
            rgba((p.manual << 8) | 0x60)
        } else {
            rgba(0xffffff00)
        })
        .cursor_move()
        .hover(move |style| style.bg(rgba(p.cell_hover)))
        .id(SharedString::from(format!("tile-{id}")))
        .on_hover(cx.listener(move |this, is_hovered, _, cx| {
            if *is_hovered {
                this.hovered = Some(hover_id.clone());
                if let Some(entry) = this.entries.iter().find(|e| e.id == hover_id) {
                    this.status = entry.name.clone().into();
                }
            } else if this.hovered.as_deref() == Some(hover_id.as_str()) {
                this.hovered = None;
                this.status = "点击图标启动 · 路径仅保存在本地配置".into();
            }
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.begin_drag(down_id.clone(), cx);
            }),
        )
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            this.drag_over(move_id.clone(), cx);
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.end_drag(up_id.clone(), cx);
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.end_drag(up_out_id.clone(), cx);
            }),
        )
        .child(
            div()
                .relative()
                .w(px(54.))
                .h(px(54.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_lg()
                .border_1()
                .border_color(if missing {
                    rgb(p.missing_border)
                } else {
                    rgba((color << 8) | 0x50)
                })
                .bg(if missing {
                    rgba(p.missing_bg)
                } else {
                    rgba((color << 8) | p.tile_alpha)
                })
                .id(SharedString::from(format!("icon-{id}")))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.launch_id(&launch_id, cx)))
                .child(visual)
                .child(if manual {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(10.))
                        .h(px(10.))
                        .rounded_full()
                        .bg(rgba(p.manual_bg))
                        .border_1()
                        .border_color(rgb(p.manual))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        .child(
            div()
                .id(SharedString::from(format!("name-{id}")))
                .w(px(96.))
                .h(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .truncate()
                .text_center()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if missing { rgb(p.missing) } else { rgb(p.text) })
                .when(label != entry.name, |line| {
                    line.tooltip({
                        let name = entry.name.clone();
                        let bg = p.surface;
                        let border = p.border;
                        let text = p.text;
                        move |_, cx: &mut App| -> AnyView {
                            cx.new(|_| NameTooltip {
                                name: name.clone().into(),
                                bg,
                                border,
                                text,
                            })
                            .into()
                        }
                    })
                })
                .child(label.to_string()),
        )
        .when(state.hovered, |tile| {
            tile.child(
                div()
                    .absolute()
                    .top_1()
                    .right_1()
                    .w(px(18.))
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .text_size(px(13.))
                    .text_color(rgb(p.text_dim))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(p.missing)).bg(rgba(p.cell_hover)))
                    .id(SharedString::from(format!("remove-{action_id}")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if manual {
                            this.remove_manual(&remove_id, cx);
                        } else {
                            this.hide_auto(&hide_id, cx);
                        }
                    }))
                    .child("×"),
            )
        })
}

/// Make a non-interactive top-bar region behave like a native title bar:
/// press and drag to move, double-click to toggle maximize.
fn title_bar_drag(element: Div, cx: &mut Context<ToolboxView>) -> Div {
    element
        .cursor_move()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                this.title_press(event, window, cx);
            }),
        )
        .on_mouse_move(cx.listener(|this, _, window, cx| {
            this.title_move(window, cx);
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.title_release(cx);
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.title_release(cx);
            }),
        )
}

fn window_button(
    id: &'static str,
    glyph: &'static str,
    action: fn(&Window),
    p: Palette,
    cx: &mut Context<ToolboxView>,
) -> impl IntoElement {
    div()
        .id(id)
        .w(px(32.))
        .h(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_size(px(13.))
        .text_color(rgb(p.text_muted))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(p.btn_hover)).text_color(rgb(p.text)))
        .on_click(cx.listener(move |_, _, window, cx| {
            action(window);
            cx.notify();
        }))
        .child(glyph)
}

fn tool_button(
    id: &'static str,
    text: impl Into<SharedString>,
    p: Palette,
    cx: &mut Context<ToolboxView>,
    f: impl Fn(&mut ToolboxView, &mut Context<ToolboxView>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(30.))
        .px_3()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(rgb(p.btn_border))
        .bg(rgb(p.btn))
        .text_size(px(12.))
        .text_color(rgb(p.btn_text))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(p.btn_hover)))
        .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
        .child(text.into())
}

impl Render for ToolboxView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let entries = self.filtered();
        let total = self.entries.len();
        let manual = self
            .entries
            .iter()
            .filter(|e| e.source == Source::Manual)
            .count();
        let missing = self.entries.iter().filter(|e| !e.exists).count();
        let status = self.status.clone();
        let theme_label = format!("{} {} ▾", self.theme.glyph(), self.theme.label());
        let hidden_count = self.data.hidden_auto.len();
        let drag_category = self
            .drag_from
            .as_ref()
            .and_then(|id| self.entries.iter().find(|e| &e.id == id))
            .map(|e| e.category);

        let mut groups = div().flex().flex_col();
        for category in Category::ALL {
            let items: Vec<&AppEntry> = entries
                .iter()
                .filter(|entry| entry.category == category)
                .collect();
            if items.is_empty() {
                continue;
            }
            let mut grid = div().flex().flex_wrap().gap_3().px_1().py_1();
            for entry in &items {
                let icon = self.icons.get(&entry.id);
                let state = ItemState {
                    hovered: self.hovered.as_deref() == Some(entry.id.as_str()),
                    dragging: self.drag_from.as_deref() == Some(entry.id.as_str()),
                    drop_target: self.drag_to.as_deref() == Some(entry.id.as_str())
                        && drag_category == Some(entry.category),
                };
                let label = single_line_label(&entry.name, window, cx);
                grid = grid.child(app_grid_item(entry, &label, icon, state, p, cx));
            }
            groups = groups
                .child(group_header(category, items.len(), p))
                .child(grid);
        }

        let content = if entries.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .h(px(200.))
                .text_color(rgb(p.text_muted))
                .child(category_tile(Category::Other, 36., p))
                .child("没有匹配的应用")
                .into_any_element()
        } else {
            groups.into_any_element()
        };

        let overlay = if self.show_add {
            let name_input = self.name_input.clone();
            let path_input = self.path_input.clone();
            Some(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(p.overlay))
                    .child(
                        div()
                            .w(px(480.))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .p_5()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(p.border))
                            .bg(rgb(p.surface))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.text))
                                    .child("添加快捷方式"),
                            )
                            .child(name_input)
                            .child(path_input)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(p.text_muted))
                                    .child("路径仅保存在本地配置，不会显示在应用网格中。"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(tool_button("cancel", "取消", p, cx, |this, cx| {
                                        this.cancel(cx)
                                    }))
                                    .child(
                                        div()
                                            .id("add-submit")
                                            .h(px(30.))
                                            .px_4()
                                            .flex()
                                            .items_center()
                                            .rounded_md()
                                            .bg(rgb(p.accent))
                                            .text_size(px(12.))
                                            .text_color(rgb(0xffffff))
                                            .cursor_pointer()
                                            .hover(|style| style.bg(rgb(p.accent_hover)))
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.submit_add(cx)),
                                            )
                                            .child("添加"),
                                    ),
                            ),
                    ),
            )
        } else {
            None
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(p.bg))
            .text_color(rgb(p.text))
            .font_family("Segoe UI")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(p.border))
                    .child(title_bar_drag(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(app_tile(p))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(p.text))
                                    .child("MWToolBox"),
                            ),
                        cx,
                    ))
                    .child(div().w(px(240.)).child(self.search.clone()))
                    .child(tool_button(
                        "filter",
                        self.filter.label(),
                        p,
                        cx,
                        |this, cx| {
                            this.theme_open = false;
                            this.filter = this.filter.next();
                            cx.notify();
                        },
                    ))
                    .child(tool_button("theme", theme_label, p, cx, |this, cx| {
                        this.theme_open = !this.theme_open;
                        cx.notify();
                    }))
                    .when(missing > 0, |bar| {
                        bar.child(tool_button(
                            "missing",
                            if self.hide_missing {
                                "⚠ 显示"
                            } else {
                                "⚠ 隐藏"
                            },
                            p,
                            cx,
                            |this, cx| {
                                this.hide_missing = !this.hide_missing;
                                cx.notify();
                            },
                        ))
                    })
                    .when(hidden_count > 0, |bar| {
                        bar.child(tool_button(
                            "restore-hidden",
                            format!("↺ 恢复隐藏({hidden_count})"),
                            p,
                            cx,
                            |this, cx| this.restore_hidden(cx),
                        ))
                    })
                    .child(tool_button("refresh", "↻", p, cx, |this, cx| {
                        this.theme_open = false;
                        this.refresh(cx)
                    }))
                    .child(
                        div()
                            .id("add-open")
                            .h(px(30.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .bg(rgb(p.accent))
                            .text_size(px(12.))
                            .text_color(rgb(0xffffff))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(p.accent_hover)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme_open = false;
                                this.open_add(cx);
                            }))
                            .child("＋ 添加"),
                    )
                    .child(title_bar_drag(div().flex_1(), cx))
                    .child(title_bar_drag(
                        div()
                            .text_xs()
                            .text_color(rgb(p.text_dim))
                            .child(format!("{total} 项 · 手动 {manual} · 缺失 {missing}")),
                        cx,
                    ))
                    .child(window_button("win-min", "─", window_ctrl::minimize, p, cx))
                    .child(window_button(
                        "win-max",
                        if window.is_maximized() { "❐" } else { "□" },
                        window_ctrl::toggle_maximize,
                        p,
                        cx,
                    ))
                    .child(
                        div()
                            .id("win-close")
                            .w(px(32.))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .text_size(px(13.))
                            .text_color(rgb(p.text_muted))
                            .cursor_pointer()
                            .hover(|style| style.text_color(rgb(p.missing)).bg(rgb(p.btn_hover)))
                            .on_click(cx.listener(|_, _, window, cx| {
                                window.remove_window();
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .id("mwtoolbox-scroll")
                    .overflow_scroll()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.theme_open {
                                this.theme_open = false;
                                cx.notify();
                            }
                        }),
                    )
                    .px_5()
                    .pb_4()
                    .child(content),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_5()
                    .py_2()
                    .border_t_1()
                    .border_color(rgb(p.border))
                    .text_xs()
                    .text_color(rgb(p.text_muted))
                    .child(status)
                    .child("Enter 启动 · Esc 关闭弹窗"),
            )
            .children(overlay)
            // Render the theme menu at the root level (after the scroll area) so
            // its hitboxes are in front of the content; an in-bar absolute child
            // is covered by the later-painted scroll container and its mousedown
            // handler closes the menu before a click can complete.
            .when(self.theme_open, |root| {
                root.child(
                    div()
                        .absolute()
                        .left(px(428.))
                        .top(px(47.))
                        .w(px(112.))
                        .flex()
                        .flex_col()
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.border))
                        .bg(rgb(p.surface))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| {
                                cx.stop_propagation();
                            }),
                        )
                        .child(theme_item("theme-dark", Theme::Dark, self.theme, p, cx))
                        .child(theme_item("theme-light", Theme::Light, self.theme, p, cx))
                        .child(theme_item("theme-sepia", Theme::Sepia, self.theme, p, cx)),
                )
            })
    }
}

impl Focusable for ToolboxView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
