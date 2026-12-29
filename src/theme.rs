//! 配色与字体：与旧版 CSS 的 dark / light 两套设计 token 一一对应。

use gpui::{Font, FontFallbacks, FontWeight, Hsla, rgba};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub sidebar: Hsla,
    pub bg: Hsla,
    pub card: Hsla,
    pub raised: Hsla,
    pub raised2: Hsla,
    pub hair: Hsla,
    pub hair2: Hsla,
    pub t1: Hsla,
    pub t2: Hsla,
    pub t3: Hsla,
    pub accent: Hsla,
    pub primary_bg: Hsla,
    pub primary_fg: Hsla,
    pub seg_on: Hsla,
    pub pos: Hsla,
    pub neg: Hsla,
    pub warn: Hsla,
    pub veil: Hsla,
    pub close_hover: Hsla,
    pub shadow: Hsla,
    pub glass: Hsla,
    pub transparent: Hsla,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Palette {
                dark,
                sidebar: rgba(0x07080dff).into(),
                bg: rgba(0x0b0d14ff).into(),
                card: rgba(0x11141cff).into(),
                raised: rgba(0x1a1e28ff).into(),
                raised2: rgba(0x222836ff).into(),
                hair: rgba(0xeef0f514).into(),
                hair2: rgba(0xeef0f521).into(),
                t1: rgba(0xeef0f5ff).into(),
                t2: rgba(0xa3a9b8ff).into(),
                t3: rgba(0x7a8296ff).into(),
                accent: rgba(0x4c9dffff).into(),
                primary_bg: rgba(0xeef0f5ff).into(),
                primary_fg: rgba(0x0b0d14ff).into(),
                seg_on: rgba(0x252b3aff).into(),
                pos: rgba(0x4cc38aff).into(),
                neg: rgba(0xe5484dff).into(),
                warn: rgba(0xd9a441ff).into(),
                veil: rgba(0x03050994).into(),
                close_hover: rgba(0xe5484d24).into(),
                shadow: rgba(0x00000099).into(),
                glass: rgba(0x0b0d14bd).into(),
                transparent: rgba(0x00000000).into(),
            }
        } else {
            Palette {
                dark,
                sidebar: rgba(0xeef1f6ff).into(),
                bg: rgba(0xf5f7faff).into(),
                card: rgba(0xffffffff).into(),
                raised: rgba(0xeceff4ff).into(),
                raised2: rgba(0xe3e8f0ff).into(),
                hair: rgba(0x11182717).into(),
                hair2: rgba(0x11182726).into(),
                t1: rgba(0x111827ff).into(),
                t2: rgba(0x4b5565ff).into(),
                t3: rgba(0x6b7487ff).into(),
                accent: rgba(0x0060dfff).into(),
                primary_bg: rgba(0x111827ff).into(),
                primary_fg: rgba(0xffffffff).into(),
                seg_on: rgba(0xffffffff).into(),
                pos: rgba(0x15803dff).into(),
                neg: rgba(0xb91c1cff).into(),
                warn: rgba(0xa16207ff).into(),
                veil: rgba(0x11182752).into(),
                close_hover: rgba(0xe5484d24).into(),
                shadow: rgba(0x11182729).into(),
                glass: rgba(0xf5f7fac7).into(),
                transparent: rgba(0x00000000).into(),
            }
        }
    }
}

pub fn white() -> Hsla {
    rgba(0xffffffff).into()
}

#[cfg(target_os = "windows")]
const SANS: (&str, &[&str]) = (
    "Segoe UI",
    &[
        "Microsoft YaHei UI",
        "Microsoft YaHei",
        "SimSun",
        "Segoe UI Emoji",
    ],
);
#[cfg(not(target_os = "windows"))]
const SANS: (&str, &[&str]) = (
    "Noto Sans CJK SC",
    &[
        "DejaVu Sans",
        "Liberation Sans",
        "Noto Sans",
        "Noto Sans Mono CJK SC",
    ],
);

#[cfg(target_os = "windows")]
const MONO: (&str, &[&str]) = ("Consolas", &["Microsoft YaHei", "SimSun", "Segoe UI"]);
#[cfg(not(target_os = "windows"))]
const MONO: (&str, &[&str]) = (
    "DejaVu Sans Mono",
    &[
        "Noto Sans CJK SC",
        "Noto Sans Mono CJK SC",
        "Liberation Mono",
        "DejaVu Sans",
    ],
);

pub fn sans_font(weight: FontWeight) -> Font {
    Font {
        family: SANS.0.into(),
        weight,
        fallbacks: Some(FontFallbacks::from_fonts(
            SANS.1.iter().map(|s| s.to_string()).collect(),
        )),
        ..Default::default()
    }
}

pub fn mono_font(weight: FontWeight) -> Font {
    Font {
        family: MONO.0.into(),
        weight,
        fallbacks: Some(FontFallbacks::from_fonts(
            MONO.1.iter().map(|s| s.to_string()).collect(),
        )),
        ..Default::default()
    }
}
