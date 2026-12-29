//! 内联 SVG 图标（lucide, 1.5 stroke），与旧版前端图标路径保持一致。

use gpui::{Hsla, Styled, Svg, px, svg};

macro_rules! icon_svg {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        )
    };
}

pub const HASH: &str = icon_svg!(
    r#"<line x1="4" y1="9" x2="20" y2="9"/><line x1="4" y1="15" x2="20" y2="15"/><line x1="10" y1="3" x2="8" y2="21"/><line x1="16" y1="3" x2="14" y2="21"/>"#
);
pub const SHIELD: &str = icon_svg!(
    r#"<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>"#
);
pub const CLOCK: &str =
    icon_svg!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#);
pub const INFO: &str = icon_svg!(
    r#"<circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16"/><line x1="12" y1="8" x2="12.01" y2="8"/>"#
);
pub const SUN: &str = icon_svg!(
    r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#
);
pub const MOON: &str = icon_svg!(r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/>"#);
pub const FILE: &str = icon_svg!(
    r#"<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/>"#
);
pub const FILES: &str = icon_svg!(
    r#"<path d="M8 3h8a2 2 0 0 1 2 2v12"/><path d="M6 7h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2z"/>"#
);
pub const UPLOAD: &str = icon_svg!(
    r#"<path d="M12 16V4"/><path d="m7 9 5-5 5 5"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>"#
);
pub const PLAY: &str = icon_svg!(r#"<path d="m8 5 11 7-11 7V5z"/>"#);
pub const COPY: &str =
    icon_svg!(r#"<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h8"/>"#);
pub const DOWNLOAD: &str = icon_svg!(
    r#"<path d="M12 4v12"/><path d="m7 11 5 5 5-5"/><path d="M4 20h16"/>"#
);
pub const TRASH: &str = icon_svg!(
    r#"<path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="m6 7 1 13h10l1-13"/>"#
);
pub const CHECK: &str = icon_svg!(r#"<path d="m5 12 4 4L19 6"/>"#);
pub const X: &str = icon_svg!(r#"<path d="M18 6 6 18M6 6l12 12"/>"#);
pub const ALERT: &str = icon_svg!(
    r#"<path d="M12 3 2 20h20L12 3z"/><line x1="12" y1="9" x2="12" y2="14"/><line x1="12" y1="17" x2="12.01" y2="17"/>"#
);
pub const CHEV: &str = icon_svg!(r#"<path d="m9 6 6 6-6 6"/>"#);
pub const CHEV_DOWN: &str = icon_svg!(r#"<path d="m6 9 6 6 6-6"/>"#);
pub const LIST: &str = icon_svg!(
    r#"<line x1="8" y1="6" x2="20" y2="6"/><line x1="8" y1="12" x2="20" y2="12"/><line x1="8" y1="18" x2="20" y2="18"/><line x1="4" y1="6" x2="4.01" y2="6"/><line x1="4" y1="12" x2="4.01" y2="12"/><line x1="4" y1="18" x2="4.01" y2="18"/>"#
);
pub const SQUARE: &str = icon_svg!(r#"<line x1="5" y1="12" x2="19" y2="12"/>"#);
pub const EXPAND: &str = icon_svg!(r#"<rect x="4" y="4" width="16" height="16" rx="2"/>"#);
pub const MONITOR: &str = icon_svg!(
    r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#
);

/// 渲染一个 SVG 图标。
pub fn icon(data: &'static str, size: f32, color: Hsla) -> Svg {
    svg().size(px(size)).flex_none().text_color(color).data(data.as_bytes())
}
