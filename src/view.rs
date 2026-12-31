//! GPUI 视图：自绘顶栏 / 侧栏 / 内容页 / 状态栏 / 弹窗 / 下拉 / 拖放高亮。
//!
//! 结构与旧版前端 `ui/index.html` 一一对应：同一套配色 token、同样的间距、
//! 圆角、字重与布局层级，不引入额外视觉改动。

use std::sync::{Arc, OnceLock};

use gpui::prelude::*;
use gpui::{
    actions, anchored, auto, deferred, div, img, point, px, relative, Anchor, AnyElement, App,
    BoxShadow, ClickEvent, ClipboardItem, Context, Div, ElementId, ExternalPaths, FileDropEvent,
    FontWeight, Hsla, Image, ImageFormat, MouseButton, MouseDownEvent, MouseMoveEvent,
    SharedString, Stateful, TextAlign, Window, WindowControlArea,
};
use integrity::hash::Algo;
use integrity::i18n::{self, t};
use integrity::model::{Lang, TaskResult, ThemeMode, CHUNK_OPTIONS};
use integrity::util::{fmt_ms, fmt_size, group_hex, short, thousands};
use integrity::{HistoryKind, VerifyRow, VerifyStatus};

use crate::app::{IntegrityApp, Modal, SelectKind};
use crate::icons::*;
use crate::theme::{mono_font, sans_font, white, Palette};

actions!(integrity, [Dismiss]);

// ---------- 基础构件 ----------

fn row() -> Div {
    div().flex().flex_row()
}

fn col() -> Div {
    div().flex().flex_col()
}

fn card(p: &Palette) -> Div {
    col()
        .bg(p.card)
        .border_1()
        .border_color(p.hair)
        .rounded(px(14.))
        .p(px(20.))
}

fn card_shadow(p: &Palette, y: f32, blur: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(y), p.shadow).blur_radius(px(blur))]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Primary,
    Normal,
    Danger,
}

fn btn(
    id: impl Into<ElementId>,
    kind: BtnKind,
    enabled: bool,
    p: &Palette,
    child: impl IntoElement,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(32.))
        .px(px(14.))
        .rounded(px(8.))
        .border_1()
        .font(sans_font(FontWeight::MEDIUM))
        .text_size(px(13.))
        .whitespace_nowrap()
        .flex_none();
    let base = match kind {
        BtnKind::Primary => base
            .bg(p.primary_bg)
            .text_color(p.primary_fg)
            .border_color(p.transparent)
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.86))),
        BtnKind::Normal => base
            .bg(p.raised)
            .text_color(p.t1)
            .border_color(p.hair2)
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(p.raised2))),
        BtnKind::Danger => base
            .bg(p.raised)
            .text_color(p.t1)
            .border_color(p.hair2)
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(p.raised2).text_color(p.neg).border_color(p.neg))
            }),
    };
    if enabled {
        base.child(child)
    } else {
        base.opacity(0.4).child(child)
    }
}

fn btn_icon(id: impl Into<ElementId>, p: &Palette, child: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .size(px(32.))
        .rounded(px(8.))
        .border_1()
        .border_color(p.hair2)
        .bg(p.raised)
        .cursor_pointer()
        .hover(|s| s.bg(p.raised2))
        .child(child)
}

fn btn_label(ic: &'static str, label: impl Into<SharedString>, color: Hsla) -> Div {
    let s: SharedString = label.into();
    row()
        .items_center()
        .gap(px(8.))
        .child(icon(ic, 14., color))
        .child(s)
}

fn tag(label: impl Into<SharedString>, p: &Palette) -> Div {
    let s: SharedString = label.into();
    row()
        .flex_none()
        .items_center()
        .h(px(20.))
        .px(px(8.))
        .rounded(px(5.))
        .bg(p.raised)
        .border_1()
        .border_color(p.hair)
        .font(mono_font(FontWeight::NORMAL))
        .text_size(px(11.))
        .text_color(p.t2)
        .whitespace_nowrap()
        .child(s)
}

fn checkbox(checked: bool, indet: bool, p: &Palette) -> Div {
    let base = row()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.))
        .rounded(px(4.))
        .border_1();
    if checked || indet {
        base.bg(p.accent)
            .border_color(p.accent)
            .when(checked, |d| d.child(icon(CHECK, 11., white())))
            .when(indet && !checked, |d| {
                d.child(div().w(px(8.)).h(px(1.5)).rounded(px(1.)).bg(white()))
            })
    } else {
        base.bg(p.card).border_color(p.hair2)
    }
}

fn status_view(lang: Lang, status: &str, p: &Palette) -> Div {
    let (color, ic, label): (Hsla, &'static str, &'static str) = match status {
        "match" => (p.pos, CHECK, t(lang, "match")),
        "mismatch" => (p.neg, X, t(lang, "mismatch")),
        "error" => (p.warn, ALERT, t(lang, "error")),
        _ => (p.t2, CHECK, t(lang, "done")),
    };
    row()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .font(sans_font(FontWeight::MEDIUM))
        .text_size(px(12.))
        .text_color(color)
        .whitespace_nowrap()
        .child(icon(ic, 13., color))
        .child(label)
}

fn seg_wrap(p: &Palette) -> Div {
    row()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .border_1()
        .border_color(p.hair)
        .rounded(px(8.))
        .bg(p.raised)
}

fn seg_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    mono: bool,
    p: &Palette,
) -> Stateful<Div> {
    let s: SharedString = label.into();
    let base = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(26.))
        .px(px(12.))
        .rounded(px(6.))
        .border_1()
        .cursor_pointer()
        .whitespace_nowrap()
        .font(if mono {
            mono_font(FontWeight::MEDIUM)
        } else {
            sans_font(FontWeight::MEDIUM)
        })
        .text_size(px(if mono { 11.5 } else { 12. }));
    if on {
        base.bg(p.seg_on)
            .text_color(p.t1)
            .border_color(p.hair2)
            .child(s)
    } else {
        base.bg(p.transparent)
            .text_color(p.t2)
            .border_color(p.transparent)
            .hover(|st| st.text_color(p.t1))
            .child(s)
    }
}

fn filecard(solid: bool, p: &Palette) -> Div {
    row()
        .items_center()
        .gap(px(14.))
        .p(px(12.))
        .rounded(px(12.))
        .bg(p.card)
        .min_h(px(60.))
        .w_full()
        .min_w(px(0.))
        .border_1()
        .border_color(p.hair2)
        .when(!solid, |d| d.border_dashed())
}

fn fileicon(ic: &'static str, p: &Palette) -> Div {
    row()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(8.))
        .bg(p.raised)
        .child(icon(ic, 18., p.t3))
}

fn filemeta() -> Div {
    div().flex().flex_col().flex_1().min_w(px(0.))
}

fn file_name(text: impl Into<SharedString>, p: &Palette) -> Div {
    let s: SharedString = text.into();
    div()
        .w_full()
        .min_w(px(0.))
        .truncate()
        .font(mono_font(FontWeight::NORMAL))
        .text_size(px(13.))
        .text_color(p.t1)
        .child(s)
}

fn file_sub(text: impl Into<SharedString>, mono: bool, p: &Palette) -> Div {
    let s: SharedString = text.into();
    div()
        .w_full()
        .min_w(px(0.))
        .truncate()
        .mt(px(4.))
        .text_size(px(12.))
        .text_color(p.t3)
        .when(mono, |d| d.font(mono_font(FontWeight::NORMAL)))
        .when(!mono, |d| d.font(sans_font(FontWeight::NORMAL)))
        .child(s)
}

fn drop_hint(label: impl Into<SharedString>, p: &Palette) -> Div {
    let s: SharedString = label.into();
    div()
        .truncate()
        .w_full()
        .font(sans_font(FontWeight::NORMAL))
        .text_size(px(13.))
        .text_color(p.t2)
        .child(s)
}

fn page_head(lang: Lang, key: &'static str, right: Option<AnyElement>, p: &Palette) -> Div {
    let title: SharedString = t(lang, key).into();
    row()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .min_w(px(0.))
        .flex_none()
        .child(
            div()
                .flex_none()
                .font(sans_font(FontWeight::MEDIUM))
                .text_size(px(28.))
                .line_height(relative(1.15))
                .text_color(p.t1)
                .child(title),
        )
        .when_some(right, |d, r| d.child(r))
}

fn section(label: impl Into<SharedString>, body: impl IntoElement, p: &Palette) -> Div {
    let s: SharedString = label.into();
    col()
        .mt(px(12.))
        .w_full()
        .min_w(px(0.))
        .flex_none()
        .child(
            div()
                .mb(px(8.))
                .font(sans_font(FontWeight::MEDIUM))
                .text_size(px(13.))
                .text_color(p.t2)
                .child(s),
        )
        .child(body)
}

fn h3(label: impl Into<SharedString>, first: bool, p: &Palette) -> Div {
    let s: SharedString = label.into();
    div()
        .font(sans_font(FontWeight::MEDIUM))
        .text_size(px(12.))
        .text_color(p.t3)
        .mb(px(12.))
        .when(!first, |d| d.mt(px(20.)))
        .child(s)
}

fn kv_block() -> Div {
    col().gap(px(10.)).w_full().min_w(px(0.))
}

fn dt_el(label: impl Into<SharedString>, p: &Palette) -> Div {
    let s: SharedString = label.into();
    div()
        .flex_none()
        .font(sans_font(FontWeight::NORMAL))
        .text_size(px(12.))
        .text_color(p.t3)
        .child(s)
}

fn kv_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    plain: bool,
    p: &Palette,
) -> Div {
    let v: SharedString = value.into();
    row()
        .items_start()
        .gap(px(16.))
        .w_full()
        .min_w(px(0.))
        .child(dt_el(label, p).w(px(104.)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_color(p.t1)
                .whitespace_normal()
                .when(plain, |d| {
                    d.font(sans_font(FontWeight::NORMAL)).text_size(px(13.))
                })
                .when(!plain, |d| {
                    d.font(mono_font(FontWeight::NORMAL)).text_size(px(12.))
                })
                .child(v),
        )
}

fn meta_cell(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    p: &Palette,
) -> Div {
    let l: SharedString = label.into();
    let v: SharedString = value.into();
    col()
        .gap(px(6.))
        .child(
            div()
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t3)
                .child(l),
        )
        .child(
            div()
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(14.))
                .text_color(p.t1)
                .child(v),
        )
}

fn stat(label: &'static str, color: Hsla, n: usize, p: &Palette) -> Div {
    col()
        .gap(px(8.))
        .child(
            row()
                .items_center()
                .gap(px(8.))
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t3)
                .child(div().flex_none().size(px(7.)).rounded(px(3.5)).bg(color))
                .child(label),
        )
        .child(
            div()
                .font(mono_font(FontWeight::MEDIUM))
                .text_size(px(28.))
                .line_height(relative(1.))
                .text_color(p.t1)
                .child(SharedString::from(n.to_string())),
        )
}

fn drop_half(label: impl Into<SharedString>, p: &Palette) -> Div {
    let s: SharedString = label.into();
    col()
        .flex_1()
        .min_w(px(0.))
        .items_center()
        .pt(px(18.))
        .rounded(px(14.))
        .border_2()
        .border_color(p.accent)
        .border_dashed()
        .bg(p.accent.opacity(0.05))
        .child(
            row()
                .items_center()
                .h(px(28.))
                .px(px(12.))
                .rounded(px(999.))
                .border_1()
                .border_color(p.hair)
                .bg(p.card)
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.accent)
                .child(s),
        )
}

fn chunk_label(chunk: usize) -> String {
    CHUNK_OPTIONS
        .iter()
        .find(|(v, _)| *v == chunk)
        .map(|(_, s)| s.to_string())
        .unwrap_or_else(|| "512 KiB".to_string())
}

fn stop_md(_: &MouseDownEvent, _: &mut Window, cx: &mut App) {
    cx.stop_propagation();
}

fn brand_image() -> &'static Arc<Image> {
    static IMG: OnceLock<Arc<Image>> = OnceLock::new();
    IMG.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../assets/icon64.png").to_vec(),
        ))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WinCtl {
    Min,
    Max,
    Close,
}

fn export_choice(
    id: &'static str,
    ic: &'static str,
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    p: &Palette,
) -> Stateful<Div> {
    let ti: SharedString = title.into();
    let de: SharedString = desc.into();
    row()
        .id(id)
        .items_center()
        .gap(px(12.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(p.raised)
        .border_1()
        .border_color(p.hair2)
        .cursor_pointer()
        .hover(|s| s.bg(p.raised2).border_color(p.accent))
        .child(icon(ic, 16., p.t3))
        .child(
            col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(4.))
                .child(
                    div()
                        .font(sans_font(FontWeight::MEDIUM))
                        .text_size(px(14.))
                        .text_color(p.t1)
                        .child(ti),
                )
                .child(
                    div()
                        .font(sans_font(FontWeight::NORMAL))
                        .text_size(px(12.))
                        .text_color(p.t3)
                        .whitespace_normal()
                        .child(de),
                ),
        )
}

fn set_row(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    last: bool,
    p: &Palette,
) -> Div {
    let k: SharedString = label.into();
    row()
        .h(px(48.))
        .items_center()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .when(!last, |d| d.border_b_1().border_color(p.hair))
        .child(
            div()
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(13.))
                .text_color(p.t2)
                .child(k),
        )
        .child(control)
}

fn kv2_row(
    a_lab: impl Into<SharedString>,
    a_val: impl Into<SharedString>,
    b_lab: impl Into<SharedString>,
    b_val: impl Into<SharedString>,
    p: &Palette,
) -> Div {
    let av: SharedString = a_val.into();
    let bv: SharedString = b_val.into();
    row()
        .items_start()
        .gap_x(px(12.))
        .gap_y(px(10.))
        .w_full()
        .min_w(px(0.))
        .child(dt_el(a_lab, p).w(px(80.)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t1)
                .whitespace_normal()
                .child(av),
        )
        .child(dt_el(b_lab, p).w(px(80.)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t1)
                .whitespace_normal()
                .child(bv),
        )
}

/// 在任意字符后插入零宽空格（U+200B），让没有空格的长摘要 / 路径可以折行
/// （对应旧版 CSS 的 `word-break: break-all`）。
fn breakable(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for ch in s.chars() {
        out.push(ch);
        out.push('\u{200b}');
    }
    out
}

// ---------- 状态辅助 ----------

impl IntegrityApp {
    fn current_task(&self) -> Option<&TaskResult> {
        let tasks = &self.calc.tasks;
        if tasks.is_empty() {
            return None;
        }
        tasks
            .iter()
            .find(|x| Some(x.id) == self.calc.focus_id)
            .or_else(|| tasks.first())
    }

    fn select_kind_id(kind: SelectKind) -> &'static str {
        match kind {
            SelectKind::ExportAlgo => "export-algo",
            SelectKind::ChunkCalc => "chunk-calc",
            SelectKind::ChunkAbout => "chunk-about",
            SelectKind::Threads => "threads",
        }
    }

    fn select_label(&self, kind: SelectKind) -> SharedString {
        match kind {
            SelectKind::ExportAlgo => SharedString::from(
                self.export_algo_now()
                    .map(|a| a.name().to_string())
                    .unwrap_or_else(|| "—".to_string()),
            ),
            SelectKind::ChunkCalc | SelectKind::ChunkAbout => {
                SharedString::from(chunk_label(self.settings.chunk))
            }
            SelectKind::Threads => SharedString::from(self.settings.threads.to_string()),
        }
    }

    fn select_options(&self, kind: SelectKind) -> Vec<SharedString> {
        match kind {
            SelectKind::ExportAlgo => self
                .available_export_algos()
                .into_iter()
                .map(|a| SharedString::from(a.name()))
                .collect(),
            SelectKind::ChunkCalc | SelectKind::ChunkAbout => CHUNK_OPTIONS
                .iter()
                .map(|(_, s)| SharedString::from(*s))
                .collect(),
            SelectKind::Threads => ["1", "2", "4", "8"]
                .iter()
                .map(|s| SharedString::from(*s))
                .collect(),
        }
    }

    fn select_index(&self, kind: SelectKind) -> Option<usize> {
        match kind {
            SelectKind::ExportAlgo => {
                let cur = self.export_algo_now()?;
                self.available_export_algos().iter().position(|a| *a == cur)
            }
            SelectKind::ChunkCalc | SelectKind::ChunkAbout => CHUNK_OPTIONS
                .iter()
                .position(|(v, _)| *v == self.settings.chunk),
            SelectKind::Threads => [1usize, 2, 4, 8]
                .iter()
                .position(|v| *v == self.settings.threads),
        }
    }

    fn choose_select(&mut self, kind: SelectKind, idx: usize, cx: &mut Context<Self>) {
        match kind {
            SelectKind::ExportAlgo => {
                if let Some(a) = self.available_export_algos().get(idx).copied() {
                    self.calc.export_algo = Some(a);
                }
            }
            SelectKind::ChunkCalc | SelectKind::ChunkAbout => {
                if let Some((v, _)) = CHUNK_OPTIONS.get(idx) {
                    self.set_chunk(*v, cx);
                }
            }
            SelectKind::Threads => {
                if let Some(v) = [1usize, 2, 4, 8].get(idx) {
                    self.set_threads(*v, cx);
                }
            }
        }
        self.open_select = None;
        cx.notify();
    }

    // ---------- 自绘下拉 ----------

    fn select_box(
        &self,
        kind: SelectKind,
        width: f32,
        disabled: bool,
        cx: &mut Context<Self>,
        p: &Palette,
    ) -> Div {
        let kid = Self::select_kind_id(kind);
        let open = self.open_select == Some(kind) && !disabled;
        let label = self.select_label(kind);

        let trigger = div()
            .id(SharedString::from(format!("select-{}", kid)))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .w(px(width))
            .h(px(32.))
            .pl(px(12.))
            .pr(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.hair2)
            .bg(p.raised)
            .font(sans_font(FontWeight::NORMAL))
            .text_size(px(13.));
        let trigger = if disabled {
            trigger
                .opacity(0.4)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(p.t3)
                        .child(label),
                )
                .child(icon(CHEV_DOWN, 14., p.t3))
        } else {
            trigger
                .cursor_pointer()
                .hover(|s| s.bg(p.raised2))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.open_select = match this.open_select {
                            Some(k) if k == kind => None,
                            _ => Some(kind),
                        };
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(p.t1)
                        .child(label),
                )
                .child(icon(CHEV_DOWN, 14., p.t3))
        };

        let wrap = div().relative().flex().flex_none().child(trigger);
        if !open {
            return wrap;
        }

        let options = self.select_options(kind);
        let selected = self.select_index(kind);
        let menu = div()
            .id(SharedString::from(format!("select-menu-{}", kid)))
            .occlude()
            .flex()
            .flex_col()
            .py(px(4.))
            .w(px(width))
            .bg(p.card)
            .border_1()
            .border_color(p.hair2)
            .rounded(px(8.))
            .shadow(card_shadow(p, 10., 30.))
            .on_mouse_down(MouseButton::Left, stop_md)
            .children(options.into_iter().enumerate().map(|(i, opt)| {
                let is_sel = Some(i) == selected;
                div()
                    .id(SharedString::from(format!("select-opt-{}-{}", kid, i)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(30.))
                    .px(px(12.))
                    .cursor_pointer()
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(13.))
                    .when(is_sel, |d| d.bg(p.raised).text_color(p.t1))
                    .when(!is_sel, |d| d.text_color(p.t2).hover(|s| s.bg(p.raised)))
                    .on_mouse_down(MouseButton::Left, stop_md)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        this.choose_select(kind, i, cx);
                    }))
                    .child(div().min_w(px(0.)).truncate().child(opt))
            }));
        wrap.child(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(36.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
            .with_priority(1),
        )
    }

    // ---------- 顶栏 ----------

    fn win_button(&self, kind: WinCtl, cx: &mut Context<Self>, p: &Palette) -> Stateful<Div> {
        let (id, ic, group, area) = match kind {
            WinCtl::Min => ("win-min", SQUARE, "tb-min", WindowControlArea::Min),
            WinCtl::Max => ("win-max", EXPAND, "tb-max", WindowControlArea::Max),
            WinCtl::Close => ("win-close", X, "tb-close", WindowControlArea::Close),
        };
        let base = div()
            .id(id)
            .occlude()
            .group(group)
            .window_control_area(area)
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .w(px(40.))
            .h(px(28.))
            .rounded(px(6.))
            .cursor_pointer();
        let base = if kind == WinCtl::Close {
            base.hover(|s| s.bg(p.close_hover))
        } else {
            base.hover(|s| s.bg(p.raised))
        };
        let base = base.child(icon(ic, 12., p.t2).group_hover(group, move |s| {
            s.text_color(if kind == WinCtl::Close { p.neg } else { p.t1 })
        }));
        #[cfg(not(target_os = "windows"))]
        let base = base
            .on_mouse_down(MouseButton::Left, stop_md)
            .on_click(cx.listener(move |_this, _: &ClickEvent, window, _cx| match kind {
                WinCtl::Min => window.minimize_window(),
                WinCtl::Max => window.zoom_window(),
                WinCtl::Close => window.remove_window(),
            }));
        #[cfg(target_os = "windows")]
        let _ = cx;
        base
    }

    fn render_topbar(&self, cx: &mut Context<Self>, p: &Palette) -> Stateful<Div> {
        let theme_ic = match self.settings.theme {
            ThemeMode::System => MONITOR,
            ThemeMode::Light => SUN,
            ThemeMode::Dark => MOON,
        };
        let bar = div()
            .id("titlebar")
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .h(px(44.))
            .pl(px(16.))
            .pr(px(12.))
            .border_b_1()
            .border_color(p.hair)
            .bg(p.glass)
            .window_control_area(WindowControlArea::Drag);
        #[cfg(not(target_os = "windows"))]
        let bar = bar.on_mouse_down(
            MouseButton::Left,
            cx.listener(|_this, ev: &MouseDownEvent, window, _cx| {
                if ev.click_count >= 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            }),
        );
        #[cfg(target_os = "windows")]
        let bar = bar;

        bar.child(
            row()
                .items_center()
                .gap(px(10.))
                .flex_none()
                .child(
                    img(brand_image().clone())
                        .w(px(20.))
                        .h(px(20.))
                        .rounded(px(5.))
                        .flex_none(),
                )
                .child(
                    div()
                        .font(sans_font(FontWeight::MEDIUM))
                        .text_size(px(15.))
                        .text_color(p.t1)
                        .child("Integrity"),
                ),
        )
        .child(div().flex_1())
        .child(
            row()
                .items_center()
                .gap(px(4.))
                .flex_none()
                .child(
                    div()
                        .id("theme-btn")
                        .occlude()
                        .group("tb-theme")
                        .on_mouse_down(MouseButton::Left, stop_md)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .w(px(32.))
                        .h(px(28.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.raised))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            let next = this.settings.theme.next();
                            this.set_theme(next, cx);
                        }))
                        .child(icon(theme_ic, 16., p.t2).group_hover("tb-theme", |s| s.text_color(p.t1))),
                )
                .child(div().w(px(1.)).h(px(16.)).bg(p.hair2).mx(px(4.)))
                .child(self.win_button(WinCtl::Min, cx, p))
                .child(self.win_button(WinCtl::Max, cx, p))
                .child(self.win_button(WinCtl::Close, cx, p)),
        )
    }

    // ---------- 侧栏 ----------

    fn render_sidebar(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let mut nav = col().gap(px(4.)).w_full();
        let items: [(&'static str, &'static str); 4] = [
            ("calc", HASH),
            ("verify", SHIELD),
            ("history", CLOCK),
            ("about", INFO),
        ];
        for (idx, (key, ic)) in items.into_iter().enumerate() {
            let active = self.page == idx;
            let label = t(lang, key);
            let item = div()
                .id(("nav", idx))
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.))
                .h(px(36.))
                .px(px(12.))
                .rounded(px(8.))
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(14.))
                .cursor_pointer();
            let item = if active {
                item.bg(p.raised)
                    .text_color(p.t1)
                    .child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(10.))
                            .w(px(2.))
                            .h(px(16.))
                            .rounded(px(2.))
                            .bg(p.accent),
                    )
                    .child(icon(ic, 16., p.t1))
                    .child(label)
            } else {
                item.text_color(p.t2)
                    .hover(|s| s.bg(p.raised).text_color(p.t1))
                    .child(icon(ic, 16., p.t3))
                    .child(label)
            };
            let item = item.on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.switch_page(idx, cx);
            }));
            nav = nav.child(item);
        }
        col()
            .flex_none()
            .w(px(244.))
            .h_full()
            .pt(px(24.))
            .px(px(12.))
            .pb(px(12.))
            .border_r_1()
            .border_color(p.hair)
            .bg(p.sidebar)
            .child(nav)
            .child(
                row()
                    .items_center()
                    .justify_between()
                    .mt(auto())
                    .pt(px(12.))
                    .px(px(12.))
                    .pb(px(4.))
                    .border_t_1()
                    .border_color(p.hair)
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t3)
                    .child("2.1.3")
                    .child("GPUI"),
            )
    }

    // ---------- 内容区 ----------

    fn render_content(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let page: AnyElement = match self.page {
            0 => self.calc_page(cx, p).into_any_element(),
            1 => self.verify_page(cx, p).into_any_element(),
            2 => self.history_page(cx, p).into_any_element(),
            _ => self.about_page(cx, p).into_any_element(),
        };
        let content = div()
            .id("content")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .overflow_y_scroll()
            .overflow_x_hidden()
            .scrollbar_width(px(8.))
            .pt(px(20.))
            .px(px(28.))
            .pb(px(24.))
            .child(page);
        let outer = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(content);
        if self.drag_active && self.page == 0 {
            outer.child(
                div()
                    .absolute()
                    .top(px(5.))
                    .left(px(5.))
                    .right(px(5.))
                    .bottom(px(5.))
                    .rounded(px(14.))
                    .border_2()
                    .border_color(p.accent)
                    .border_dashed()
                    .bg(p.accent.opacity(0.05)),
            )
        } else if self.drag_active && self.page == 1 {
            outer.child(
                div()
                    .absolute()
                    .top(px(5.))
                    .left(px(5.))
                    .right(px(5.))
                    .bottom(px(5.))
                    .flex()
                    .flex_row()
                    .gap(px(12.))
                    .child(drop_half(t(lang, "manifest"), p))
                    .child(drop_half(t(lang, "targets"), p)),
            )
        } else {
            outer
        }
    }

    // ---------- 计算页 ----------

    fn calc_page(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let has_export = !self.available_export_algos().is_empty();

        let head_right = row()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(self.select_box(SelectKind::ExportAlgo, 132., !has_export, cx, p))
            .child(
                btn(
                    "calc-export",
                    BtnKind::Normal,
                    has_export,
                    p,
                    btn_label(DOWNLOAD, t(lang, "exportList"), p.t1),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.export_clicked(cx)
                })),
            )
            .child(
                btn("calc-clear", BtnKind::Normal, true, p, t(lang, "clear")).on_click(
                    cx.listener(|this, _: &ClickEvent, _window, cx| this.calc_clear(cx)),
                ),
            );

        let mut page = col()
            .flex_none()
            .w_full()
            .min_w(px(0.))
            .child(page_head(lang, "calc", Some(head_right.into_any_element()), p));

        // ---- 文件 ----
        let files = &self.calc.files;
        let files_body: AnyElement = if files.is_empty() {
            filecard(false, p)
                .child(fileicon(UPLOAD, p))
                .child(
                    filemeta()
                        .child(drop_hint(t(lang, "dropFile"), p))
                        .child(file_sub(t(lang, "multi"), false, p)),
                )
                .child(
                    btn("calc-pick", BtnKind::Normal, true, p, t(lang, "pickFiles")).on_click(
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.pick_calc_files(cx)),
                    ),
                )
                .into_any_element()
        } else {
            let total: u64 = files.iter().map(|f| f.size).sum();
            let one = files.len() == 1;
            let title = if one {
                files[0].name.clone()
            } else {
                format!("{} {}", files.len(), t(lang, "filesN"))
            };
            let sub = if one {
                format!("{} · {}", fmt_size(total), files[0].path.display())
            } else {
                fmt_size(total)
            };
            filecard(true, p)
                .child(fileicon(if one { FILE } else { FILES }, p))
                .child(
                    filemeta()
                        .child(file_name(title, p))
                        .child(file_sub(sub, true, p)),
                )
                .child(
                    row()
                        .flex_none()
                        .gap(px(8.))
                        .child(
                            btn("calc-add", BtnKind::Normal, true, p, t(lang, "add")).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.pick_calc_files(cx)
                                }),
                            ),
                        )
                        .child(
                            btn_icon("calc-remove-all", p, icon(X, 14., p.t1)).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.calc_remove_all(cx)
                                }),
                            ),
                        ),
                )
                .into_any_element()
        };
        page = page.child(section(t(lang, "files"), files_body, p));

        if files.len() >= 2 {
            let mut list = div()
                .id("calc-file-list")
                .mt(px(6.))
                .border_1()
                .border_color(p.hair)
                .rounded(px(14.))
                .bg(p.card)
                .overflow_hidden()
                .flex()
                .flex_col()
                .w_full()
                .min_w(px(0.));
            let last = files.len() - 1;
            for (i, f) in files.iter().enumerate() {
                let focused = self.file_is_focused(f);
                let fid = f.id;
                let g = format!("fl-x-{}", fid);
                let r0 = div()
                    .id(("calc-file", fid))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .h(px(28.))
                    .px(px(12.))
                    .cursor_pointer()
                    .when(i < last, |d| d.border_b_1().border_color(p.hair));
                let r1 = if focused {
                    r0.bg(p.raised).child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .bottom(px(0.))
                            .w(px(2.))
                            .bg(p.accent),
                    )
                } else {
                    r0.hover(|s| s.bg(p.raised))
                };
                let name_el = div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font(mono_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t1)
                    .child(f.name.clone());
                let size_el = div()
                    .flex_none()
                    .font(mono_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t3)
                    .child(fmt_size(f.size));
                let x_el = div()
                    .id(("calc-file-x", fid))
                    .group(g.clone())
                    .flex()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .size(px(20.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.raised))
                    .on_mouse_down(MouseButton::Left, stop_md)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        cx.stop_propagation();
                        this.calc_remove_file(i, cx);
                    }))
                    .child(icon(X, 12., p.t3).group_hover(g, |s| s.text_color(p.t1)));
                list = list.child(
                    r1.child(name_el)
                        .child(size_el)
                        .child(x_el)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.set_focus(fid, cx);
                        })),
                );
            }
            page = page.child(div().flex_none().w_full().min_w(px(0.)).child(list));
        }

        // ---- 算法 ----
        let mut seg = seg_wrap(p);
        for (i, a) in Algo::ALL.iter().copied().enumerate() {
            let on = self.calc.algos.contains(&a);
            seg = seg.child(
                seg_item(("calc-algo", i), a.name(), on, true, p).on_click(cx.listener(
                    move |this, _: &ClickEvent, _window, cx| this.toggle_algo(a, cx),
                )),
            );
        }
        let running = self.calc.running;
        let run_child = if running {
            btn_label(X, t(lang, "cancel"), p.primary_fg)
        } else {
            btn_label(PLAY, t(lang, "calcBtn"), p.primary_fg)
        };
        let algo_card = card(p).p(px(12.)).child(
            row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .w_full()
                .min_w(px(0.))
                .child(seg)
                .child(
                    row()
                        .flex_none()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .font(sans_font(FontWeight::NORMAL))
                                .text_size(px(12.))
                                .text_color(p.t3)
                                .child(t(lang, "chunk")),
                        )
                        .child(self.select_box(SelectKind::ChunkCalc, 132., false, cx, p))
                        .child(
                            btn("calc-run", BtnKind::Primary, true, p, run_child).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.start_calc(cx)
                                }),
                            ),
                        ),
                ),
        );
        page = page.child(section(t(lang, "algos"), algo_card, p));

        // ---- 进度 ----
        if let Some(prog) = &self.calc.progress {
            let pct = if prog.total > 0 {
                (((prog.read as f64 / prog.total as f64) * 100.0).round() as u32).min(100)
            } else {
                100
            };
            let lit = ((pct as f32) / 100.0 * 64.0).round() as usize;
            let mut ruler = row().items_end().gap(px(2.)).h(px(16.)).mb(px(12.));
            for i in 0..64 {
                let tick = if i < lit {
                    div().flex_1().h(px(16.)).rounded(px(1.)).bg(p.accent)
                } else {
                    div().flex_1().h(px(9.)).rounded(px(1.)).bg(p.hair2)
                };
                ruler = ruler.child(tick);
            }
            let file_part = if !prog.name.is_empty() {
                format!(" · {}", short(&prog.name, 20))
            } else {
                String::new()
            };
            let meta_left = format!(
                "{} / {} B{}",
                i18n::calc_progress_read(lang, prog.read),
                thousands(prog.total),
                file_part
            );
            let box_el = col()
                .px(px(20.))
                .py(px(16.))
                .bg(p.card)
                .border_1()
                .border_color(p.hair)
                .rounded(px(14.))
                .child(
                    row()
                        .justify_between()
                        .mb(px(12.))
                        .font(mono_font(FontWeight::NORMAL))
                        .text_size(px(12.))
                        .text_color(p.t3)
                        .child(meta_left)
                        .child(SharedString::from(format!("{}%", pct))),
                )
                .child(ruler)
                .child(
                    div()
                        .flex()
                        .h(px(3.))
                        .rounded(px(2.))
                        .bg(p.hair)
                        .overflow_hidden()
                        .w_full()
                        .child(
                            div()
                                .h(px(3.))
                                .rounded(px(2.))
                                .bg(p.accent)
                                .w(relative(pct as f32 / 100.0)),
                        ),
                )
                .child(
                    row()
                        .justify_between()
                        .mt(px(12.))
                        .font(mono_font(FontWeight::NORMAL))
                        .text_size(px(12.))
                        .text_color(p.t3)
                        .child(SharedString::from(format!(
                            "{} {} · {}",
                            t(lang, "blocks"),
                            prog.chunks,
                            fmt_size(self.settings.chunk as u64)
                        )))
                        .child(SharedString::from(i18n::fmt_threads(
                            lang,
                            self.settings.threads,
                        ))),
                );
            page = page.child(
                div()
                    .mt(px(12.))
                    .w_full()
                    .min_w(px(0.))
                    .flex_none()
                    .child(box_el),
            );
        }

        // ---- 结果 ----
        let result_body: AnyElement = if let Some(err) = &self.calc.error {
            card(p)
                .child(
                    row()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .w_full()
                        .min_w(px(0.))
                        .child(status_view(lang, "error", p))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_align(TextAlign::Right)
                                .font(mono_font(FontWeight::NORMAL))
                                .text_size(px(12.))
                                .text_color(p.t3)
                                .child(err.clone()),
                        ),
                )
                .into_any_element()
        } else if self.calc.tasks.is_empty() {
            card(p)
                .p(px(32.))
                .items_center()
                .justify_center()
                .child(
                    div()
                        .font(sans_font(FontWeight::NORMAL))
                        .text_size(px(13.))
                        .text_color(p.t3)
                        .text_align(TextAlign::Center)
                        .child(t(lang, "noResult")),
                )
                .into_any_element()
        } else if let Some(task) = self.current_task() {
            let hero_algo = self.hero_algo_for(task);
            let hash = task.hash(hero_algo).unwrap_or("").to_string();
            let cur_file = task.file.name.clone();
            let cur_id = task.id;

            let file_label = row()
                .items_center()
                .gap(px(6.))
                .min_w(px(0.))
                .max_w(px(300.))
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t3)
                .child(icon(FILE, 12., p.t3).opacity(0.75))
                .child(div().flex_1().min_w(px(0.)).truncate().child(cur_file));

            let mut tabs = seg_wrap(p);
            for (i, x) in task.algos.iter().copied().enumerate() {
                let on = x == hero_algo;
                tabs = tabs.child(
                    seg_item(("hero-algo", i), x.name(), on, true, p).on_click(cx.listener(
                        move |this, _: &ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            this.calc.hero_algo = Some(x);
                            cx.notify();
                        },
                    )),
                );
            }

            let hero_actions = row()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(
                    btn(
                        "hero-copy",
                        BtnKind::Normal,
                        true,
                        p,
                        btn_label(COPY, t(lang, "copy"), p.t1),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        let digest = this.current_task().map(|tk| {
                            let a = this.hero_algo_for(tk);
                            tk.hash(a).unwrap_or("").to_string()
                        });
                        if let Some(h) = digest {
                            cx.write_to_clipboard(ClipboardItem::new_string(h));
                            let msg = t(this.lang(), "copiedDigest").to_string();
                            this.show_toast(msg, cx);
                        }
                    })),
                )
                .child(
                    btn(
                        "hero-detail",
                        BtnKind::Normal,
                        true,
                        p,
                        btn_label(LIST, t(lang, "detail"), p.t1),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        if let Some(tk) = this.current_task().cloned() {
                            this.modal = Modal::CalcDetail(tk);
                            cx.notify();
                        }
                    })),
                );

            let mut digest = row()
                .flex_wrap()
                .gap_x(px(14.))
                .gap_y(px(6.))
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(18.))
                .line_height(relative(1.5))
                .text_color(p.t1);
            for g in group_hex(&hash) {
                digest = digest.child(div().flex_none().whitespace_nowrap().child(g));
            }

            let size_note = if task.file.size == 0 {
                format!(" · {}", t(lang, "emptyFile"))
            } else {
                String::new()
            };
            let elapsed = fmt_ms(task.times_ms.get(&hero_algo).copied().unwrap_or(0.0));
            let meta = div()
                .grid()
                .grid_cols(4)
                .gap(px(16.))
                .mt(px(10.))
                .pt(px(10.))
                .border_t_1()
                .border_color(p.hair)
                .w_full()
                .min_w(px(0.))
                .child(meta_cell(
                    t(lang, "size"),
                    format!("{}{}", fmt_size(task.file.size), size_note),
                    p,
                ))
                .child(meta_cell(t(lang, "elapsed"), elapsed, p))
                .child(meta_cell(t(lang, "chunkK"), task.chunks.len().to_string(), p))
                .child(meta_cell(t(lang, "read"), fmt_size(task.bytes), p));

            let hero = col()
                .p(px(14.))
                .bg(p.card)
                .border_1()
                .border_color(p.hair)
                .rounded(px(14.))
                .child(
                    row()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .mb(px(10.))
                        .flex_none()
                        .w_full()
                        .min_w(px(0.))
                        .child(
                            row()
                                .flex_1()
                                .min_w(px(0.))
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .child(file_label)
                                .child(tabs),
                        )
                        .child(hero_actions),
                )
                .child(
                    div()
                        .bg(p.raised)
                        .border_1()
                        .border_color(p.hair)
                        .rounded(px(10.))
                        .px(px(14.))
                        .py(px(12.))
                        .child(digest),
                )
                .child(meta);

            let mut table = card(p).p(px(8.)).pb(px(4.)).mt(px(16.)).child(
                row()
                    .items_center()
                    .pb(px(8.))
                    .border_b_1()
                    .border_color(p.hair)
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t3)
                    .whitespace_nowrap()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .pl(px(4.))
                            .pr(px(12.))
                            .child(t(lang, "thFile")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(180.))
                            .px(px(12.))
                            .child(t(lang, "thAlgos")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(200.))
                            .px(px(12.))
                            .child(t(lang, "thDigest")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(88.))
                            .px(px(12.))
                            .child(t(lang, "thStatus")),
                    )
                    .child(div().flex_none().w(px(30.)).pl(px(12.)).pr(px(4.))),
            );

            let last = self.calc.tasks.len().saturating_sub(1);
            for (i, x) in self.calc.tasks.iter().enumerate() {
                let pa = x.preferred(self.settings.default_algo);
                let digest_short = short(x.hash(pa).unwrap_or(""), 20);
                let is_cur = x.id == cur_id;
                let xid = x.id;
                let r0 = div()
                    .id(("calc-row", xid))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_h(px(34.))
                    .min_w(px(0.))
                    .w_full()
                    .cursor_pointer()
                    .when(i < last, |d| d.border_b_1().border_color(p.hair))
                    .hover(|s| s.bg(p.raised));
                let r1 = if is_cur {
                    r0.bg(p.raised).child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .bottom(px(0.))
                            .w(px(2.))
                            .bg(p.accent),
                    )
                } else {
                    r0
                };
                let r2 = r1
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .pl(px(4.))
                            .pr(px(12.))
                            .child(
                                div()
                                    .max_w(px(280.))
                                    .min_w(px(0.))
                                    .truncate()
                                    .font(mono_font(FontWeight::NORMAL))
                                    .text_size(px(13.))
                                    .text_color(p.t1)
                                    .child(x.file.name.clone()),
                            ),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(180.))
                            .px(px(12.))
                            .py(px(4.))
                            .flex_wrap()
                            .gap_x(px(3.))
                            .gap_y(px(4.))
                            .children(x.algos.iter().map(|a| tag(a.name(), p))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(200.))
                            .px(px(12.))
                            .truncate()
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(12.))
                            .text_color(p.t2)
                            .child(digest_short),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(88.))
                            .px(px(12.))
                            .items_center()
                            .child(status_view(lang, "done", p)),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(30.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .child(icon(CHEV, 14., p.t3)),
                    );
                table = table.child(r2.on_click(cx.listener(
                    move |this, _: &ClickEvent, _window, cx| {
                        this.set_focus(xid, cx);
                        if let Some(tk) = this.calc.tasks.iter().find(|v| v.id == xid).cloned() {
                            this.modal = Modal::CalcDetail(tk);
                            cx.notify();
                        }
                    },
                )));
            }

            col()
                .w_full()
                .min_w(px(0.))
                .child(hero)
                .child(table)
                .into_any_element()
        } else {
            div().into_any_element()
        };
        page = page.child(section(t(lang, "result"), result_body, p));
        page
    }

    // ---------- 校验页 ----------

    fn verify_page(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let head_right = row().flex_none().items_center().gap(px(8.)).child(
            btn("verify-clear", BtnKind::Normal, true, p, t(lang, "clear")).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.verify_clear(window, cx)),
            ),
        );
        let mut page = col()
            .flex_none()
            .w_full()
            .min_w(px(0.))
            .child(page_head(
                lang,
                "verify",
                Some(head_right.into_any_element()),
                p,
            ));

        // ---- 输入检查 ----
        let checks = self.verify.checks.clone().unwrap_or_default();
        let items: [(&'static str, usize); 4] = [
            (t(lang, "cTraversal"), checks.traversal),
            (t(lang, "cAbsolute"), checks.absolute),
            (t(lang, "cControl"), checks.control),
            (t(lang, "cFmtEnc"), checks.format + checks.encoding),
        ];
        let mut grid = div()
            .grid()
            .grid_cols(4)
            .w_full()
            .min_w(px(0.))
            .border_1()
            .border_color(p.hair)
            .rounded(px(14.))
            .overflow_hidden()
            .bg(p.card);
        for (i, (k, v)) in items.into_iter().enumerate() {
            let (color, ic, label): (Hsla, &'static str, String) = if v > 0 {
                (p.warn, ALERT, format!("{} {}", t(lang, "blocked"), v))
            } else {
                (p.pos, CHECK, t(lang, "passed").to_string())
            };
            grid = grid.child(
                col()
                    .px(px(16.))
                    .py(px(12.))
                    .min_w(px(0.))
                    .when(i < 3, |d| d.border_r_1().border_color(p.hair))
                    .child(
                        div()
                            .font(sans_font(FontWeight::NORMAL))
                            .text_size(px(12.))
                            .text_color(p.t3)
                            .mb(px(8.))
                            .child(k),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap(px(6.))
                            .font(sans_font(FontWeight::MEDIUM))
                            .text_size(px(12.))
                            .text_color(color)
                            .child(icon(ic, 13., color))
                            .child(SharedString::from(label)),
                    ),
            );
        }
        page = page.child(section(t(lang, "inputChecks"), grid, p));

        // ---- 清单 / 目标文件 ----
        let m_card: AnyElement = if !self.verify.manifests.is_empty() {
            let n = self.verify.manifests.len();
            let (title, sub) = if n == 1 {
                let m = &self.verify.manifests[0];
                (
                    m.name.clone(),
                    format!("{} · {} {}", m.path, m.lines, t(lang, "lines")),
                )
            } else {
                let names = self
                    .verify
                    .manifests
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ");
                (format!("{} {}", n, t(lang, "manifests")), names)
            };
            filecard(true, p)
                .min_w(px(0.))
                .child(fileicon(LIST, p))
                .child(filemeta().child(file_name(title, p)).child(file_sub(sub, true, p)))
                .child(
                    row()
                        .flex_none()
                        .gap(px(8.))
                        .child(
                            btn("m-pick", BtnKind::Normal, true, p, t(lang, "replace")).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.pick_manifest(cx)
                                }),
                            ),
                        )
                        .child(
                            btn_icon("m-remove", p, icon(X, 14., p.t1)).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.verify_remove_manifest(cx)
                                }),
                            ),
                        ),
                )
                .into_any_element()
        } else {
            filecard(false, p)
                .min_w(px(0.))
                .child(fileicon(LIST, p))
                .child(
                    filemeta()
                        .child(drop_hint(t(lang, "dropManifest"), p))
                        .child(file_sub(
                            format!(".sha256 · .sha1 · .md5 · {}", t(lang, "multi")),
                            true,
                            p,
                        )),
                )
                .child(
                    btn("m-pick", BtnKind::Normal, true, p, t(lang, "pickManifest")).on_click(
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.pick_manifest(cx)),
                    ),
                )
                .into_any_element()
        };

        let n_targets = self.verify.targets.len();
        let t_card: AnyElement = if n_targets > 0 {
            let total: u64 = self.verify.targets.iter().map(|f| f.size).sum();
            let title = if n_targets == 1 {
                self.verify.targets[0].name.clone()
            } else {
                format!("{} {}", n_targets, t(lang, "filesN"))
            };
            filecard(true, p)
                .min_w(px(0.))
                .child(fileicon(FILES, p))
                .child(filemeta().child(file_name(title, p)).child(file_sub(fmt_size(total), true, p)))
                .child(
                    row()
                        .flex_none()
                        .gap(px(8.))
                        .child(
                            btn("t-pick", BtnKind::Normal, true, p, t(lang, "replace")).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.pick_targets(cx)
                                }),
                            ),
                        )
                        .child(
                            btn_icon("t-remove", p, icon(X, 14., p.t1)).on_click(
                                cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.verify_remove_targets(cx)
                                }),
                            ),
                        ),
                )
                .into_any_element()
        } else {
            filecard(false, p)
                .min_w(px(0.))
                .child(fileicon(FILES, p))
                .child(
                    filemeta()
                        .child(drop_hint(t(lang, "dropFile"), p))
                        .child(file_sub(t(lang, "multi"), false, p)),
                )
                .child(
                    btn("t-pick", BtnKind::Normal, true, p, t(lang, "pickFiles")).on_click(
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.pick_targets(cx)),
                    ),
                )
                .into_any_element()
        };

        page = page.child(section(
            t(lang, "manifest"),
            div()
                .grid()
                .grid_cols(2)
                .gap(px(16.))
                .w_full()
                .min_w(px(0.))
                .child(m_card)
                .child(t_card),
            p,
        ));

        // ---- 预期值 ----
        let mut exp_seg = seg_wrap(p);
        for (i, a) in Algo::ALL.iter().copied().enumerate() {
            exp_seg = exp_seg.child(
                seg_item(("exp-algo", i), a.name(), self.exp_algo == a, true, p).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.set_exp_algo(a, window, cx);
                    }),
                ),
            );
        }
        let exp_card = card(p).p(px(12.)).child(
            row()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .w_full()
                .min_w(px(0.))
                .child(exp_seg)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(240.))
                        .child(self.exp_input.clone()),
                ),
        );
        page = page.child(section(t(lang, "expectedSec"), exp_card, p));

        // ---- 元信息 + 校验按钮 ----
        let manual = !self.exp_input.read(cx).value().trim().is_empty();
        let left = if manual {
            t(lang, "manual").to_string()
        } else if !self.verify.manifests.is_empty() {
            let total_entries: usize = self.verify.manifests.iter().map(|m| m.entries).sum();
            format!("{} {}", total_entries, t(lang, "entries"))
        } else {
            format!("{} —", t(lang, "manifest"))
        };
        let meta_text = format!("{} · {} {}", left, n_targets, t(lang, "filesN"));
        let running = self.verify.running;
        let verify_child = if running {
            btn_label(X, t(lang, "cancel"), p.primary_fg)
        } else {
            btn_label(SHIELD, t(lang, "verifyBtn"), p.primary_fg)
        };
        let meta_row = row()
            .mt(px(12.))
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .w_full()
            .min_w(px(0.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t3)
                    .child(meta_text),
            )
            .child(
                btn("verify-run", BtnKind::Primary, true, p, verify_child).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.start_verify(window, cx)),
                ),
            );
        page = page.child(meta_row);

        // ---- 汇总 ----
        let n_match = self
            .verify
            .rows
            .iter()
            .filter(|r| r.status == VerifyStatus::Match)
            .count();
        let n_mismatch = self
            .verify
            .rows
            .iter()
            .filter(|r| r.status == VerifyStatus::Mismatch)
            .count();
        let n_error = self
            .verify
            .rows
            .iter()
            .filter(|r| r.status == VerifyStatus::Error)
            .count();
        let total = self.verify.rows.len().max(1) as f32;
        let summary = card(p)
            .p(px(16.))
            .child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap(px(16.))
                    .w_full()
                    .min_w(px(0.))
                    .child(stat(t(lang, "match"), p.pos, n_match, p))
                    .child(stat(t(lang, "mismatch"), p.neg, n_mismatch, p))
                    .child(stat(t(lang, "error"), p.warn, n_error, p)),
            )
            .child(
                row()
                    .h(px(4.))
                    .rounded(px(2.))
                    .overflow_hidden()
                    .bg(p.hair)
                    .mt(px(12.))
                    .w_full()
                    .child(
                        div()
                            .flex_none()
                            .h(px(4.))
                            .w(relative(n_match as f32 / total))
                            .bg(p.pos),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(4.))
                            .w(relative(n_mismatch as f32 / total))
                            .bg(p.neg),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(4.))
                            .w(relative(n_error as f32 / total))
                            .bg(p.warn),
                    ),
            );
        page = page.child(
            div()
                .mt(px(12.))
                .w_full()
                .min_w(px(0.))
                .flex_none()
                .child(summary),
        );

        // ---- 结果表 ----
        let mut vtable = card(p).p(px(8.)).pb(px(4.)).child(
            row()
                .items_center()
                .pb(px(8.))
                .border_b_1()
                .border_color(p.hair)
                .font(sans_font(FontWeight::NORMAL))
                .text_size(px(12.))
                .text_color(p.t3)
                .whitespace_nowrap()
                .w_full()
                .child(
                    div()
                        .flex_none()
                        .w(px(100.))
                        .pl(px(4.))
                        .pr(px(12.))
                        .child(t(lang, "thStatus")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .px(px(12.))
                        .child(t(lang, "thFile")),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(150.))
                        .px(px(12.))
                        .child(t(lang, "thExpect")),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(150.))
                        .px(px(12.))
                        .child(t(lang, "thActual")),
                )
                .child(div().flex_none().w(px(30.)).pl(px(12.)).pr(px(4.))),
        );
        if self.verify.rows.is_empty() {
            vtable = vtable.child(
                div()
                    .h(px(56.))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(13.))
                    .text_color(p.t3)
                    .child(t(lang, "noResult")),
            );
        } else {
            let last = self.verify.rows.len() - 1;
            for (i, r) in self.verify.rows.iter().enumerate() {
                let r_owned = r.clone();
                let file_cell = row()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(12.))
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(280.))
                            .min_w(px(0.))
                            .truncate()
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(13.))
                            .text_color(p.t1)
                            .child(r.file.clone()),
                    )
                    .when_some(r.reason.as_ref(), |d, reason| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .font(sans_font(FontWeight::NORMAL))
                                .text_size(px(11.))
                                .text_color(p.t3)
                                .child(i18n::tr_reason(lang, reason)),
                        )
                    });
                let actual_color = if r.status == VerifyStatus::Mismatch {
                    p.neg
                } else {
                    p.t2
                };
                let actual_text = r
                    .actual
                    .as_deref()
                    .map(|s| short(s, 16))
                    .unwrap_or_else(|| "—".to_string());
                let vrow = div()
                    .id(("verify-row", i))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_h(px(34.))
                    .min_w(px(0.))
                    .w_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.raised))
                    .when(i < last, |d| d.border_b_1().border_color(p.hair))
                    .child(
                        row()
                            .flex_none()
                            .w(px(100.))
                            .pl(px(4.))
                            .pr(px(12.))
                            .items_center()
                            .child(status_view(lang, r.status.code(), p)),
                    )
                    .child(file_cell)
                    .child(
                        div()
                            .flex_none()
                            .w(px(150.))
                            .px(px(12.))
                            .min_w(px(0.))
                            .truncate()
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(12.))
                            .text_color(p.t2)
                            .child(short(&r.expect, 16)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(150.))
                            .px(px(12.))
                            .min_w(px(0.))
                            .truncate()
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(12.))
                            .text_color(actual_color)
                            .child(actual_text),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(30.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .child(icon(CHEV, 14., p.t3)),
                    );
                vtable = vtable.child(vrow.on_click(cx.listener(
                    move |this, _: &ClickEvent, _window, cx| {
                        this.modal = Modal::VerifyDetail(r_owned.clone());
                        cx.notify();
                    },
                )));
            }
        }
        page = page.child(section(t(lang, "result"), vtable, p));
        page
    }

    // ---------- 历史页 ----------

    fn history_page(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let sel_n = self.hist_sel.len();
        let total = self.history.len();
        let del_label = format!(
            "{}{}",
            t(lang, "delSel"),
            if sel_n > 0 {
                format!(" ({})", sel_n)
            } else {
                String::new()
            }
        );
        let del_btn = btn(
            "hist-del",
            BtnKind::Danger,
            sel_n > 0,
            p,
            row()
                .items_center()
                .gap(px(8.))
                .child(icon(TRASH, 14., p.t1).group_hover("hist-del", |s| s.text_color(p.neg)))
                .child(SharedString::from(del_label)),
        )
        .when(sel_n > 0, |d| d.group("hist-del"))
        .on_click(
            cx.listener(|this, _: &ClickEvent, _window, cx| this.history_delete_selected(cx)),
        );
        let head_right = row()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(del_btn)
            .child(
                btn(
                    "hist-clear",
                    BtnKind::Normal,
                    true,
                    p,
                    t(lang, "clearHistory"),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.history_clear_all(cx)
                })),
            );

        let sel_row = row()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .mt(px(12.))
            .mb(px(12.))
            .px(px(4.))
            .w_full()
            .child(
                div()
                    .id("sel-all")
                    .flex()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(13.))
                    .text_color(p.t2)
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.history_toggle_select_all(cx)
                    }))
                    .child(checkbox(
                        total > 0 && sel_n == total,
                        sel_n > 0 && sel_n < total,
                        p,
                    ))
                    .child(t(lang, "selectAll")),
            )
            .child(
                div()
                    .font(mono_font(FontWeight::NORMAL))
                    .text_size(px(12.))
                    .text_color(p.t3)
                    .child(SharedString::from(if sel_n > 0 {
                        format!("{} {} {}", t(lang, "selected"), sel_n, t(lang, "items"))
                    } else {
                        format!("{} {}", total, t(lang, "items"))
                    })),
            );

        let header = row()
            .items_center()
            .pb(px(8.))
            .border_b_1()
            .border_color(p.hair)
            .font(sans_font(FontWeight::NORMAL))
            .text_size(px(12.))
            .text_color(p.t3)
            .whitespace_nowrap()
            .w_full()
            .child(div().flex_none().w(px(36.)).pl(px(4.)).pr(px(12.)))
            .child(
                div()
                    .flex_none()
                    .w(px(80.))
                    .px(px(12.))
                    .child(t(lang, "thType")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(12.))
                    .child(t(lang, "thName")),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(180.))
                    .px(px(12.))
                    .child(t(lang, "thAlgos")),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(96.))
                    .px(px(12.))
                    .child(t(lang, "thResult")),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(110.))
                    .px(px(12.))
                    .child(t(lang, "thTime")),
            )
            .child(div().flex_none().w(px(30.)).pl(px(12.)).pr(px(4.)));

        let mut table = card(p).p(px(8.)).pb(px(4.)).child(header);
        if self.history.is_empty() {
            table = table.child(
                div()
                    .h(px(56.))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .font(sans_font(FontWeight::NORMAL))
                    .text_size(px(13.))
                    .text_color(p.t3)
                    .child(t(lang, "noRecord")),
            );
        } else {
            let last = self.history.len() - 1;
            for (i, h) in self.history.iter().enumerate() {
                let hid = h.id;
                let selected = self.hist_sel.contains(&hid);
                let kind_key = match h.kind {
                    HistoryKind::Calc => "calc",
                    HistoryKind::Verify => "verify",
                };
                let algos_text = h
                    .algos
                    .iter()
                    .map(|a| a.name())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let cb_cell = row()
                    .flex_none()
                    .w(px(36.))
                    .pl(px(4.))
                    .pr(px(12.))
                    .items_center()
                    .child(
                        div()
                            .id(("hist-cb", hid))
                            .flex()
                            .flex_none()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, stop_md)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                cx.stop_propagation();
                                this.history_toggle_one(hid, cx);
                            }))
                            .child(checkbox(selected, false, p)),
                    );
                let hrow = div()
                    .id(("hist-row", hid))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_h(px(34.))
                    .min_w(px(0.))
                    .w_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.raised))
                    .when(i < last, |d| d.border_b_1().border_color(p.hair))
                    .child(cb_cell)
                    .child(
                        row()
                            .flex_none()
                            .w(px(80.))
                            .px(px(12.))
                            .items_center()
                            .child(tag(t(lang, kind_key), p)),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).px(px(12.)).child(
                            div()
                                .max_w(px(280.))
                                .min_w(px(0.))
                                .truncate()
                                .font(mono_font(FontWeight::NORMAL))
                                .text_size(px(13.))
                                .text_color(p.t1)
                                .child(h.name.clone()),
                        ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(180.))
                            .px(px(12.))
                            .py(px(4.))
                            .min_w(px(0.))
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(13.))
                            .text_color(p.t2)
                            .whitespace_normal()
                            .child(algos_text),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(96.))
                            .px(px(12.))
                            .items_center()
                            .child(status_view(lang, &h.status, p)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(110.))
                            .px(px(12.))
                            .font(mono_font(FontWeight::NORMAL))
                            .text_size(px(12.))
                            .text_color(p.t2)
                            .whitespace_nowrap()
                            .child(h.stamp.clone()),
                    )
                    .child(
                        row()
                            .flex_none()
                            .w(px(30.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .child(icon(CHEV, 14., p.t3)),
                    );
                table = table.child(hrow.on_click(cx.listener(
                    move |this, _: &ClickEvent, _window, cx| {
                        this.open_history_detail(hid, cx);
                    },
                )));
            }
        }

        col()
            .flex_none()
            .w_full()
            .min_w(px(0.))
            .child(page_head(
                lang,
                "history",
                Some(head_right.into_any_element()),
                p,
            ))
            .child(sel_row)
            .child(table)
    }

    // ---------- 关于页 ----------

    fn about_page(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        let mut theme_seg = seg_wrap(p);
        for (i, mode) in ThemeMode::ALL.iter().copied().enumerate() {
            theme_seg = theme_seg.child(
                seg_item(
                    ("theme-seg", i),
                    i18n::theme_label(lang, mode),
                    self.settings.theme == mode,
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_theme(mode, cx)
                })),
            );
        }
        let mut lang_seg = seg_wrap(p);
        for (i, l) in Lang::ALL.iter().copied().enumerate() {
            lang_seg = lang_seg.child(
                seg_item(("lang-seg", i), l.label(), self.settings.lang == l, false, p).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.set_lang(l, window, cx)
                    }),
                ),
            );
        }
        let mut default_seg = seg_wrap(p);
        for (i, a) in Algo::ALL.iter().copied().enumerate() {
            default_seg = default_seg.child(
                seg_item(
                    ("default-algo", i),
                    a.name(),
                    self.settings.default_algo == a,
                    true,
                    p,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_default_algo(a, cx)
                })),
            );
        }
        let mut remember_seg = seg_wrap(p);
        for (i, (key, on)) in [("on", true), ("off", false)].into_iter().enumerate() {
            remember_seg = remember_seg.child(
                seg_item(
                    ("remember-algo", i),
                    t(lang, key),
                    self.settings.remember_calc_algos == on,
                    false,
                    p,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_remember_calc_algos(on, cx)
                })),
            );
        }
        let settings_card = card(p)
            .pt(px(4.))
            .pb(px(4.))
            .px(px(20.))
            .child(set_row(t(lang, "theme"), theme_seg, false, p))
            .child(set_row(t(lang, "lang"), lang_seg, false, p))
            .child(set_row(t(lang, "defaultAlgo"), default_seg, false, p))
            .child(set_row(t(lang, "rememberCalcAlgos"), remember_seg, false, p))
            .child(set_row(
                t(lang, "chunkSize"),
                self.select_box(SelectKind::ChunkAbout, 132., false, cx, p),
                false,
                p,
            ))
            .child(set_row(
                t(lang, "threads"),
                self.select_box(SelectKind::Threads, 132., false, cx, p),
                true,
                p,
            ));

        let about_card = card(p).child(
            col()
                .gap(px(10.))
                .w_full()
                .min_w(px(0.))
                .child(kv2_row(
                    t(lang, "version"),
                    "2.1.3",
                    t(lang, "build"),
                    format!("GPUI 0.3 · Rust · {}", env!("INTEGRITY_TARGET")),
                    p,
                ))
                .child(kv2_row(
                    t(lang, "license"),
                    "MIT",
                    t(lang, "deps"),
                    "gpui · sha2 · sha1 · md-5 · rayon",
                    p,
                )),
        );

        col()
            .flex_none()
            .w_full()
            .min_w(px(0.))
            .child(page_head(lang, "about", None, p))
            .child(section(t(lang, "settings"), settings_card, p))
            .child(section(t(lang, "aboutSec"), about_card, p))
    }

    // ---------- 状态栏 ----------

    fn render_statusbar(&self, p: &Palette) -> Div {
        let lang = self.lang();
        row()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(30.))
            .px(px(16.))
            .border_t_1()
            .border_color(p.hair)
            .bg(p.sidebar)
            .font(mono_font(FontWeight::NORMAL))
            .text_size(px(11.))
            .text_color(p.t3)
            .w_full()
            .child(self.status_left.clone())
            .child(SharedString::from(format!(
                "{} · {}",
                chunk_label(self.settings.chunk),
                i18n::fmt_threads(lang, self.settings.threads)
            )))
    }

    // ---------- 弹窗 ----------

    fn modal_calc_body(&self, task: &TaskResult, lang: Lang, p: &Palette) -> Div {
        let kv = kv_block()
            .child(kv_row(t(lang, "nameK"), task.file.name.clone(), false, p))
            .child(kv_row(
                t(lang, "pathK"),
                breakable(&task.file.path.display().to_string()),
                false,
                p,
            ))
            .child(kv_row(t(lang, "size"), fmt_size(task.file.size), false, p))
            .child(kv_row(
                t(lang, "modified"),
                if task.file.modified.is_empty() {
                    "—".to_string()
                } else {
                    task.file.modified.clone()
                },
                false,
                p,
            ));
        let mut tbl = col().w_full().min_w(px(0.)).child(
            row()
                .items_center()
                .py(px(6.))
                .border_b_1()
                .border_color(p.hair)
                .font(mono_font(FontWeight::NORMAL))
                .text_size(px(11.5))
                .text_color(p.t3)
                .w_full()
                .child(
                    div()
                        .flex_none()
                        .w(px(84.))
                        .px(px(8.))
                        .child(t(lang, "algoK")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .px(px(8.))
                        .child(t(lang, "thDigest")),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(96.))
                        .px(px(8.))
                        .text_align(TextAlign::Right)
                        .child(t(lang, "elapsed")),
                ),
        );
        let last = task.algos.len().saturating_sub(1);
        for (i, a) in task.algos.iter().copied().enumerate() {
            let hash = task.hash(a).unwrap_or("").to_string();
            let ms = task.times_ms.get(&a).copied().unwrap_or(0.0);
            tbl = tbl.child(
                row()
                    .items_start()
                    .w_full()
                    .min_w(px(0.))
                    .font(mono_font(FontWeight::NORMAL))
                    .text_size(px(11.5))
                    .when(i < last, |d| d.border_b_1().border_color(p.hair))
                    .child(
                        div()
                            .flex_none()
                            .w(px(84.))
                            .px(px(8.))
                            .py(px(8.))
                            .whitespace_nowrap()
                            .text_color(p.t1)
                            .child(a.name()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .px(px(8.))
                            .py(px(8.))
                            .text_color(p.t2)
                            .whitespace_normal()
                            .child(breakable(&hash)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(96.))
                            .px(px(8.))
                            .py(px(8.))
                            .whitespace_nowrap()
                            .text_color(p.t3)
                            .text_align(TextAlign::Right)
                            .child(fmt_ms(ms)),
                    ),
            );
        }
        col()
            .w_full()
            .min_w(px(0.))
            .child(h3(t(lang, "fileSec"), true, p))
            .child(kv)
            .child(h3(
                format!("{} · {}", t(lang, "calcSec"), task.algos.len()),
                false,
                p,
            ))
            .child(tbl)
    }

    fn modal_verify_body(&self, r: &VerifyRow, lang: Lang, p: &Palette) -> Div {
        let manifest = if r.manifest == "manual" {
            t(lang, "manual").to_string()
        } else if r.manifest.is_empty() {
            "—".to_string()
        } else {
            breakable(&r.manifest)
        };
        let kv = kv_block()
            .child(kv_row(t(lang, "manifestK"), manifest, false, p))
            .child(kv_row(t(lang, "nameK"), r.file.clone(), false, p))
            .child(kv_row(t(lang, "pathK"), "—", false, p))
            .child(kv_row(t(lang, "algoK"), r.algo.name(), false, p))
            .child(kv_row(t(lang, "expectK"), breakable(&r.expect), false, p))
            .child(kv_row(
                t(lang, "actualK"),
                breakable(r.actual.as_deref().unwrap_or("—")),
                false,
                p,
            ))
            .child(kv_row(t(lang, "resultK"), t(lang, r.status.code()), true, p))
            .child(kv_row(
                t(lang, "reasonK"),
                r.reason
                    .as_deref()
                    .map(|s| i18n::tr_reason(lang, s))
                    .unwrap_or_else(|| "—".to_string()),
                true,
                p,
            ))
            .child(kv_row(t(lang, "size"), fmt_size(r.size), false, p))
            .child(kv_row(t(lang, "chunkK"), r.chunks.to_string(), false, p));
        col()
            .w_full()
            .min_w(px(0.))
            .child(h3(t(lang, "verifySec"), true, p))
            .child(kv)
    }

    fn modal_export_body(&self, cx: &mut Context<Self>, p: &Palette) -> Div {
        let lang = self.lang();
        col()
            .gap(px(12.))
            .w_full()
            .min_w(px(0.))
            .child(
                export_choice(
                    "export-by-file",
                    FILES,
                    t(lang, "exportByFile"),
                    t(lang, "exportByFileDesc"),
                    p,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    this.modal = Modal::None;
                    this.export_by_file_prompt(cx);
                    cx.notify();
                })),
            )
            .child(
                export_choice(
                    "export-batch",
                    FILE,
                    t(lang, "exportBatch"),
                    t(lang, "exportBatchDesc"),
                    p,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    if let Some(a) = this.export_algo_now() {
                        this.modal = Modal::None;
                        this.export_whole_prompt(a, cx);
                        cx.notify();
                    }
                })),
            )
    }

    fn render_modal(&self, window: &Window, cx: &mut Context<Self>, p: &Palette) -> Option<AnyElement> {
        let (title_key, show_copy) = match &self.modal {
            Modal::None => return None,
            Modal::CalcDetail(_) => ("detailTitle", true),
            Modal::VerifyDetail(_) => ("detailTitle", true),
            Modal::Export => ("exportTitle", false),
        };
        let lang = self.lang();
        let body: AnyElement = match &self.modal {
            Modal::CalcDetail(task) => self.modal_calc_body(task, lang, p).into_any_element(),
            Modal::VerifyDetail(row) => self.modal_verify_body(row, lang, p).into_any_element(),
            Modal::Export => self.modal_export_body(cx, p).into_any_element(),
            Modal::None => unreachable!(),
        };
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);
        let vh = f32::from(vp.height);
        let width = (vw - 48.0).min(560.0).max(0.0);
        let max_h = (vh * 0.88).min(720.0).max(0.0);
        let body_max_h = (max_h - 112.0).max(0.0);

        let overlay = div()
            .id("modal-overlay")
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .p(px(24.))
            .bg(p.veil)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.modal = Modal::None;
                    this.open_select = None;
                    cx.notify();
                }),
            )
            .child(
                col()
                    .id("modal-box")
                    .relative()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .w(px(width))
                    .max_h(px(max_h))
                    .border_1()
                    .border_color(p.hair2)
                    .rounded(px(16.))
                    .bg(p.card)
                    .shadow(card_shadow(p, 28., 80.))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, stop_md)
                    .child(
                        row()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .h(px(52.))
                            .pl(px(20.))
                            .pr(px(16.))
                            .border_b_1()
                            .border_color(p.hair)
                            .child(
                                div()
                                    .font(sans_font(FontWeight::MEDIUM))
                                    .text_size(px(15.))
                                    .text_color(p.t1)
                                    .child(t(lang, title_key)),
                            )
                            .child(
                                btn_icon("modal-close", p, icon(X, 14., p.t1)).on_click(
                                    cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.modal = Modal::None;
                                        cx.notify();
                                    }),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .id("modal-body")
                            .flex()
                            .flex_col()
                            .flex_none()
                            .max_h(px(body_max_h))
                            .overflow_y_scroll()
                            .overflow_x_hidden()
                            .p(px(20.))
                            .scrollbar_width(px(6.))
                            .child(body),
                    )
                    .child(
                        row()
                            .flex_none()
                            .items_center()
                            .justify_end()
                            .gap(px(8.))
                            .h(px(60.))
                            .px(px(20.))
                            .border_t_1()
                            .border_color(p.hair)
                            .when(show_copy, |d| {
                                d.child(
                                    btn(
                                        "modal-copy",
                                        BtnKind::Normal,
                                        true,
                                        p,
                                        btn_label(COPY, t(lang, "copy"), p.t1),
                                    )
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, _window, cx| {
                                            let text = this.modal_copy_text();
                                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                                            let msg = t(this.lang(), "copied").to_string();
                                            this.show_toast(msg, cx);
                                        },
                                    )),
                                )
                            })
                            .child(
                                btn("modal-ok", BtnKind::Primary, true, p, t(lang, "close"))
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, _window, cx| {
                                            this.modal = Modal::None;
                                            cx.notify();
                                        },
                                    )),
                            ),
                    ),
            );
        Some(overlay.into_any_element())
    }
}

impl Render for IntegrityApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.dark());
        let modal = self.render_modal(window, cx, &p);
        let toast = self.toast.clone();

        let root = div()
            .id("root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(p.bg)
            .text_color(p.t1)
            .font(sans_font(FontWeight::NORMAL))
            .text_size(px(14.))
            .line_height(relative(1.25))
            .track_focus(&self.root_focus)
            .on_action(cx.listener(|this, _: &Dismiss, _window, cx| this.dismiss(cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                    if this.open_select.is_some() {
                        this.open_select = None;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                if !this.drag_active
                    && ev.pressed_button == Some(MouseButton::Left)
                    && this.page <= 1
                    && cx.has_active_drag()
                {
                    this.drag_active = true;
                    cx.notify();
                }
            }))
            .on_file_drop_exit(cx.listener(|this, _: &FileDropEvent, _window, cx| {
                if this.drag_active {
                    this.drag_active = false;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let v = paths.paths().to_vec();
                this.handle_drop(&v, window, cx);
            }))
            .child(self.render_topbar(cx, &p))
            .child(
                row()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .min_w(px(0.))
                    .child(self.render_sidebar(cx, &p))
                    .child(self.render_content(cx, &p)),
            )
            .child(self.render_statusbar(&p));

        let root = if let Some(m) = modal {
            root.child(m)
        } else {
            root
        };
        if let Some(msg) = toast {
            root.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .bottom(px(44.))
                    .flex()
                    .flex_row()
                    .justify_center()
                    .child(
                        div()
                            .flex_none()
                            .px(px(16.))
                            .py(px(10.))
                            .border_1()
                            .border_color(p.hair2)
                            .rounded(px(8.))
                            .bg(p.card)
                            .font(sans_font(FontWeight::NORMAL))
                            .text_size(px(13.))
                            .text_color(p.t1)
                            .shadow(card_shadow(&p, 28., 80.))
                            .child(msg),
                    ),
            )
        } else {
            root
        }
    }
}
