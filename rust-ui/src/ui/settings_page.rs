use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    scroll::ScrollableElement,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;

use crate::gui_app::PulseMarkApp;
use pulsemark::model;

impl PulseMarkApp {
    pub(crate) fn render_settings_page(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let card_bg = cx.theme().background;
        let card_border = cx.theme().border;
        let primary = cx.theme().primary;
        let fg = cx.theme().foreground;
        let vp_w = f32::from(window.viewport_size().width);
        let content_w = (vp_w - 40.0).clamp(640.0, 920.0);
        let dark = cx.theme().mode.is_dark();
        let reduced_motion = self.settings.reduced_motion;
        let strip_nav = self.settings.strip_nav;
        let settings_file = model::settings_path().to_string_lossy().to_string();
        let cli_detail = self.external_cli_detail.clone();

        let section_card =
            |icon: IconName, title: &'static str, subtitle: &'static str, body: Vec<AnyElement>| {
                v_flex()
                    .w_full()
                    .gap_3()
                    .p_4()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(card_border)
                    .bg(card_bg)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .size(px(32.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.))
                                    .bg(primary.opacity(0.12))
                                    .child(Icon::new(icon).size(px(16.)).text_color(primary)),
                            )
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(div().text_sm().font_semibold().text_color(fg).child(title))
                                    .child(div().text_xs().text_color(muted).child(subtitle)),
                            ),
                    )
                    .child(div().h(px(1.)).w_full().bg(card_border))
                    .children(body)
            };

        let row = |title: &'static str, desc: &'static str, control: AnyElement| -> AnyElement {
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().text_sm().text_color(fg).child(title))
                        .child(div().text_xs().text_color(muted).child(desc)),
                )
                .child(control)
                .into_any_element()
        };

        div()
            .size_full()
            .bg(cx.theme().muted)
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w(px(content_w))
                    .mx_auto()
                    .py_6()
                    .gap_4()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        Icon::new(IconName::Settings)
                                            .size(px(22.))
                                            .text_color(primary),
                                    )
                                    .child(
                                        v_flex()
                                            .child(div().text_xl().font_semibold().child("设置"))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child("所有更改会自动保存到本地，重启后依然生效"),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("settings-back")
                                    .ghost()
                                    .small()
                                    .label("← 返回")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let back = this.previous_page;
                                        this.set_page(back, cx);
                                    })),
                            ),
                    )
                    .child(section_card(
                        IconName::Palette,
                        "外观与性能",
                        "主题配色与动画偏好",
                        vec![
                            row(
                                "深色主题",
                                "与顶部导航栏主题按钮实时同步",
                                Switch::new("settings-dark-theme")
                                    .checked(dark)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_theme(window, cx);
                                    }))
                                    .into_any_element(),
                            ),
                            row(
                                "精简动效（低开销）",
                                "关闭多余过渡动画，降低 GPU 占用",
                                Switch::new("settings-reduced-motion")
                                    .checked(reduced_motion)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings.reduced_motion =
                                            !this.settings.reduced_motion;
                                        let _ = this.settings.save();
                                        cx.notify();
                                    }))
                                    .into_any_element(),
                            ),
                        ],
                    ))
                    .child(section_card(
                        IconName::FileText,
                        "混合转换引擎",
                        "配置内置 Rust 规则与外部 Python markitdown CLI 兜底路径",
                        vec![
                            row(
                                "默认过滤 HTML 导航 / 页脚",
                                "解析网页与 .html 时自动移除 nav / footer / aside 噪声",
                                Switch::new("settings-strip-nav")
                                    .checked(strip_nav)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings.strip_nav = !this.settings.strip_nav;
                                        let _ = this.settings.save();
                                        cx.notify();
                                    }))
                                    .into_any_element(),
                            ),
                            v_flex()
                                .w_full()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(fg)
                                        .child("外部 markitdown CLI 路径（留空自动查找）"),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Input::new(&self.cli_path_input).w_full()),
                                        )
                                        .child(
                                            Button::new("probe-cli")
                                                .small()
                                                .label("检测环境")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.save_cli_path_and_probe(cx);
                                                })),
                                        ),
                                )
                                .child(div().text_xs().text_color(muted).child(cli_detail))
                                .into_any_element(),
                        ],
                    ))
                    .child(section_card(
                        IconName::FolderOpen,
                        "导出与配置文件",
                        "批量转换的目标目录与设置保存位置",
                        vec![
                            v_flex()
                                .w_full()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(fg)
                                        .child("默认导出目录（批量模式勾选指定目录时生效）"),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Input::new(&self.export_dir_input).w_full()),
                                        )
                                        .child(
                                            Button::new("pick-export-dir")
                                                .small()
                                                .label("浏览…")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.pick_export_folder(window, cx);
                                                })),
                                        ),
                                )
                                .into_any_element(),
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("配置文件：{settings_file}"))
                                .into_any_element(),
                        ],
                    )),
            )
    }
}
