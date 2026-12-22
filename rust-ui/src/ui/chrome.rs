use gpui_kit::assets::IconName;
use gpui_kit::base::{Selectable, StyledExt as _};
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    spinner::Spinner,
    tab::{Tab, TabBar},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::gui_app::{Page, PulseMarkApp};

impl PulseMarkApp {
    pub(crate) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let engine_label = self.settings.engine_mode.short_label();
        let cli_badge = match self.external_cli_available {
            Some(true) => ("CLI 就绪", cx.theme().green),
            Some(false) => ("仅内置", muted),
            None => ("检测中", cx.theme().yellow),
        };

        TitleBar::new().child(
            h_flex()
                .w_full()
                .h_full()
                .items_center()
                .gap_2()
                .pr(px(8.))
                .child(img(self.app_icon.clone()).size(px(20.)).flex_shrink_0())
                .child(div().text_sm().font_semibold().child("PulseMark"))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("混合文档转 Markdown"),
                )
                .child(div().flex_1())
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .px_2()
                        .py(px(2.))
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background.opacity(0.8))
                        .text_xs()
                        .text_color(muted)
                        .child(div().size(px(6.)).rounded_full().bg(cli_badge.1))
                        .child(format!("{engine_label} · {}", cli_badge.0)),
                ),
        )
    }

    pub(crate) fn render_error_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let err = self.last_error.clone().unwrap_or_default();
        let danger = cx.theme().danger;
        div().when(self.last_error.is_some(), |this| {
            this.child(
                h_flex()
                    .w_full()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(danger.opacity(0.4))
                    .bg(danger.opacity(0.10))
                    .child(Icon::new(IconName::TriangleAlert).size(px(14.)).text_color(danger))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(err),
                    )
                    .child(
                        Button::new("dismiss-error")
                            .ghost()
                            .xsmall()
                            .label("关闭")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.last_error = None;
                                cx.notify();
                            })),
                    ),
            )
        })
    }

    pub(crate) fn render_nav_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let busy = self.converting || self.batch_running;
        let status_color = if busy {
            cx.theme().yellow
        } else if self.last_error.is_some() {
            cx.theme().danger
        } else if self.last_output.is_some() {
            cx.theme().green
        } else {
            muted
        };
        let status_text = if self.converting {
            "转换中"
        } else if self.batch_running {
            "批量处理中"
        } else if self.last_error.is_some() {
            "出错"
        } else if self.last_output.is_some() {
            "已完成"
        } else {
            "空闲"
        };

        let entity = cx.entity();
        let tabs = TabBar::new("main-navigation")
            .underline()
            .selected_index(self.page.index())
            .on_click(move |index, _, cx| {
                if let Some(page) = Page::ALL.get(*index).copied() {
                    entity.update(cx, |this, cx| this.set_page(page, cx));
                }
            })
            .children(
                Page::ALL
                    .into_iter()
                    .map(|page| Tab::new().label(page.label())),
            );

        h_flex()
            .h(px(44.))
            .w_full()
            .px_4()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(div().h_full().flex().items_center().child(tabs))
            .child(div().flex_1())
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("theme-toggle")
                            .ghost()
                            .small()
                            .icon(if cx.theme().mode.is_dark() {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            })
                            .tooltip("切换浅色 / 深色主题")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_theme(window, cx);
                            })),
                    )
                    .child(
                        Button::new("open-settings")
                            .ghost()
                            .small()
                            .selected(self.page == Page::Settings)
                            .icon(IconName::Settings)
                            .tooltip("设置")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.page == Page::Settings {
                                    let back = this.previous_page;
                                    this.set_page(back, cx);
                                } else {
                                    this.set_page(Page::Settings, cx);
                                }
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .when(busy, |this| {
                                this.child(Spinner::new().xsmall().color(status_color))
                            })
                            .when(!busy, |this| {
                                this.child(div().size(px(7.)).rounded_full().bg(status_color))
                            })
                            .child(status_text),
                    ),
            )
    }

    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let dot_color = if self.converting || self.batch_running {
            cx.theme().yellow
        } else if self.last_error.is_some() {
            cx.theme().danger
        } else {
            cx.theme().green
        };
        let stats = if let Some(out) = &self.last_output {
            format!(
                "{} · {} · {} ms · {} 字符",
                out.detected_format.to_uppercase(),
                out.engine.label(),
                out.duration_ms,
                out.output_chars
            )
        } else {
            "支持 PDF / DOCX / XLSX / PPTX / EPUB / HTML / CSV / JSON / ZIP / URL".to_string()
        };

        h_flex()
            .h(px(28.))
            .w_full()
            .px_3()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .text_xs()
            .text_color(muted)
            .child(div().size(px(6.)).rounded_full().bg(dot_color))
            .child(div().flex_1().min_w_0().child(self.status.clone()))
            .child(div().flex_shrink_0().child(stats))
    }
}
