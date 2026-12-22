use gpui_kit::component::{
    ActiveTheme, IndexPath, Theme,
    select::{SearchableVec, SelectState},
    v_flex,
};
use gpui_kit::*;

use crate::gui_app::{PulseMarkApp, StringSelect};

pub(crate) fn make_select(
    items: Vec<String>,
    selected_index: usize,
    window: &mut Window,
    cx: &mut Context<PulseMarkApp>,
) -> StringSelect {
    let idx = if items.is_empty() {
        None
    } else {
        Some(IndexPath::new(selected_index.min(items.len() - 1)))
    };
    cx.new(|cx| SelectState::new(SearchableVec::new(items), idx, window, cx))
}

pub(crate) fn field(
    label: &'static str,
    muted: Hsla,
    control: impl IntoElement,
) -> impl IntoElement {
    v_flex()
        .gap_1()
        .min_w_0()
        .child(div().text_xs().text_color(muted).child(label))
        .child(control)
}

/// Applies NoxiousKoala1's light/dark brand palette (shared with PulseUART) to GPUI Kit's active theme.
pub(crate) fn apply_brand_theme(cx: &mut App) {
    let dark = cx.theme().mode.is_dark();
    let (primary, hover, active, canvas, surface, title_bar, border) = if dark {
        (
            gpui_kit::rgb(0x3aa0f3).into(),
            gpui_kit::rgb(0x52b0ff).into(),
            gpui_kit::rgb(0x2886d6).into(),
            gpui_kit::rgb(0x101317).into(),
            gpui_kit::rgb(0x191d24).into(),
            gpui_kit::rgb(0x14181e).into(),
            gpui_kit::rgb(0x29303b).into(),
        )
    } else {
        (
            gpui_kit::rgb(0x0067c0).into(),
            gpui_kit::rgb(0x005aa7).into(),
            gpui_kit::rgb(0x004f93).into(),
            gpui_kit::rgb(0xf2f5f9).into(),
            gpui_kit::rgb(0xffffff).into(),
            gpui_kit::rgb(0xf8fafc).into(),
            gpui_kit::rgb(0xdfe5ee).into(),
        )
    };
    let foreground: Hsla = gpui_kit::rgb(0xffffff).into();
    Theme::update(cx, |theme| {
        theme.primary = primary;
        theme.primary_hover = hover;
        theme.primary_active = active;
        theme.primary_foreground = foreground;
        theme.button_primary = primary;
        theme.button_primary_hover = hover;
        theme.button_primary_active = active;
        theme.button_primary_foreground = foreground;
        theme.ring = primary;
        theme.background = surface;
        theme.muted = canvas;
        theme.title_bar = title_bar;
        theme.border = border;
    });
}
