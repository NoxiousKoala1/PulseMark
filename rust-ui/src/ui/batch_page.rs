use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::Input,
    scroll::ScrollableElement,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::gui_app::PulseMarkApp;
use crate::ui::field;
use pulsemark::model::BatchOutputMode;

impl PulseMarkApp {
    pub(crate) fn render_batch_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let card_bg = cx.theme().background;
        let border = cx.theme().border;
        let primary = cx.theme().primary;
        let green = cx.theme().green;
        let danger = cx.theme().danger;
        let sidebar_w = px(self.settings.sidebar_width);
        let resize_active = self.sidebar_resizing;
        let resize_color = if resize_active || self.sidebar_resize_hovered {
            primary.opacity(0.65)
        } else {
            border
        };

        let sidebar = v_flex()
            .w(sidebar_w)
            .flex_shrink_0()
            .h_full()
            .p_4()
            .gap_4()
            .bg(card_bg)
            .overflow_y_scrollbar()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().font_semibold().child("批量转换"))
                    .child(
                        Button::new("pick-batch-dir")
                            .ghost()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label("选择目录")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_batch_folder(cx);
                            })),
                    ),
            )
            .child(field(
                "输入文件夹",
                muted,
                Input::new(&self.batch_dir_input).w_full(),
            ))
            .child(field(
                "扩展名过滤（逗号分隔）",
                muted,
                Input::new(&self.batch_ext_input).w_full(),
            ))
            .child(
                Checkbox::new("batch-recursive")
                    .label("递归扫描子目录")
                    .checked(self.settings.batch_recursive)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.batch_recursive = !this.settings.batch_recursive;
                        let _ = this.settings.save();
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("batch-output-mode")
                    .label("输出到指定导出目录（否则同目录生成）")
                    .checked(self.settings.batch_output_mode == BatchOutputMode::TargetDirectory)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.batch_output_mode = match this.settings.batch_output_mode {
                            BatchOutputMode::AlongsideSource => BatchOutputMode::TargetDirectory,
                            BatchOutputMode::TargetDirectory => BatchOutputMode::AlongsideSource,
                        };
                        let _ = this.settings.save();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("run-batch")
                    .primary()
                    .w_full()
                    .disabled(self.batch_running)
                    .when(self.batch_running, |b| b.child(Spinner::new().xsmall()))
                    .label(if self.batch_running {
                        "正在批量转换…"
                    } else {
                        "开始批量转换"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_batch_convert(cx);
                    })),
            );

        let rows = self.batch_results.clone();
        let summary = format!(
            "已完成 {} / {} 项（成功 {}，失败 {}）",
            self.batch_done, self.batch_total, self.batch_succeeded, self.batch_failed
        );

        let list_area = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_4()
            .gap_3()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().font_semibold().child("执行日志"))
                    .child(div().text_xs().text_color(muted).child(summary)),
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
                    .when(rows.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .py_12()
                                .child(
                                    Icon::new(IconName::FolderOpen)
                                        .size(px(28.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .child("选择文件夹后点击“开始批量转换”"),
                                ),
                        )
                    })
                    .children(rows.into_iter().map(|item| {
                        let color = if item.success { green } else { danger };
                        let tag = if item.success { "成功" } else { "失败" };
                        h_flex()
                            .w_full()
                            .px_3()
                            .py_2()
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
                                    .child(tag),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_medium()
                                            .child(item.source),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(item.message),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{} · {} ms", item.engine_label, item.duration_ms)),
                            )
                    })),
            );

        let resize_handle = div()
            .id("batch-sidebar-resize")
            .w(px(5.))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .flex()
            .items_center()
            .justify_center()
            .bg(card_bg)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.sidebar_resize_hovered != *hovered {
                    this.sidebar_resize_hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.sidebar_resizing = true;
                    this.sidebar_resize_start_x = f32::from(event.position.x);
                    this.sidebar_resize_start_w = this.settings.sidebar_width;
                    cx.notify();
                }),
            )
            .child(div().w(if resize_active || self.sidebar_resize_hovered { px(2.) } else { px(1.) }).h_full().bg(resize_color));

        h_flex()
            .size_full()
            .overflow_hidden()
            .child(sidebar)
            .child(resize_handle)
            .child(list_area)
    }
}
