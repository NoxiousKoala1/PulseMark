use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    scroll::ScrollableElement,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::gui_app::PulseMarkApp;

impl PulseMarkApp {
    pub(crate) fn render_history_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let card_bg = cx.theme().background;
        let border = cx.theme().border;
        let green = cx.theme().green;
        let danger = cx.theme().danger;
        let items = self.settings.history.clone();

        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(div().text_lg().font_semibold().child("转换历史"))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("共记录 {} 条（本地保存）", items.len())),
                            ),
                    )
                    .child(
                        Button::new("clear-history")
                            .ghost()
                            .small()
                            .label("清空历史")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.history.clear();
                                let _ = this.settings.save();
                                this.status = "已清空转换历史。".into();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(border)
                    .bg(card_bg)
                    .overflow_y_scrollbar()
                    .when(items.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .py_12()
                                .child(
                                    Icon::new(IconName::RotateCw)
                                        .size(px(28.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .child("暂无转换记录"),
                                ),
                        )
                    })
                    .children(items.into_iter().map(|entry| {
                        let color = if entry.success { green } else { danger };
                        let status = if entry.success { "成功" } else { "失败" };
                        let source = entry.source.clone();
                        h_flex()
                            .w_full()
                            .px_3()
                            .py_2p5()
                            .gap_3()
                            .items_center()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(border)
                            .bg(cx.theme().muted.opacity(0.45))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(color.opacity(0.14))
                                    .text_xs()
                                    .text_color(color)
                                    .child(status),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(div().text_xs().font_medium().child(entry.source))
                                    .child(div().text_xs().text_color(muted).child(format!(
                                        "{} · {} · {} · {} ms · {}",
                                        entry.timestamp,
                                        entry.detected_format.to_uppercase(),
                                        entry.engine.label(),
                                        entry.duration_ms,
                                        entry.message
                                    ))),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rerun-{}", entry.timestamp)))
                                    .ghost()
                                    .xsmall()
                                    .label("载入")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.load_source_into_editor(source.clone(), window, cx);
                                    })),
                            )
                    })),
            )
    }
}
