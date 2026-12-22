use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    h_flex,
    input::{Input, Textarea},
    scroll::ScrollableElement,
    select::Select,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::gui_app::PulseMarkApp;
use crate::ui::field;
use pulsemark::model::format_bytes;

impl PulseMarkApp {
    pub(crate) fn render_convert_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let card_bg = cx.theme().background;
        let border = cx.theme().border;
        let primary = cx.theme().primary;
        let sidebar_w = px(self.settings.sidebar_width);
        let resize_active = self.sidebar_resizing;
        let resize_color = if resize_active || self.sidebar_resize_hovered {
            primary.opacity(0.65)
        } else {
            border
        };

        let stat_card = |label: &'static str, value: String, hint: String, accent: Option<Hsla>| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(border)
                .bg(card_bg)
                .child(div().text_xs().text_color(muted).child(label))
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(accent.unwrap_or_else(|| cx.theme().foreground))
                        .child(value),
                )
                .child(div().text_xs().text_color(muted).child(hint))
        };

        let (fmt_val, engine_val, time_val, chars_val, warnings_count, fallback_note) =
            if let Some(out) = &self.last_output {
                (
                    out.detected_format.to_uppercase(),
                    out.engine.label().to_string(),
                    format!("{} ms", out.duration_ms),
                    out.output_chars.to_string(),
                    out.warnings.len(),
                    out.fallback_reason.clone(),
                )
            } else {
                (
                    "-".to_string(),
                    self.settings.engine_mode.short_label().to_string(),
                    "-".to_string(),
                    "0".to_string(),
                    0,
                    None,
                )
            };

        let input_size_hint = self
            .last_output
            .as_ref()
            .and_then(|o| o.input_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| "源文件 / URL".to_string());

        let warnings_list = self
            .last_output
            .as_ref()
            .map(|o| o.warnings.clone())
            .unwrap_or_default();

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
                    .child(div().text_sm().font_semibold().child("文档输入"))
                    .child(
                        Button::new("pick-file")
                            .ghost()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label("选择文件")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_single_file(cx);
                            })),
                    ),
            )
            .child(field(
                "本地文件路径或网页 / YouTube URL",
                muted,
                Input::new(&self.source_input).w_full(),
            ))
            .child(field(
                "引擎模式",
                muted,
                Select::new(&self.engine_select).w_full(),
            ))
            .child(
                Button::new("run-convert")
                    .primary()
                    .w_full()
                    .disabled(self.converting)
                    .when(self.converting, |b| b.child(Spinner::new().xsmall()))
                    .label(if self.converting {
                        "正在转换…"
                    } else {
                        "转换为 Markdown"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_single_convert(cx);
                    })),
            )
            .child(div().h(px(1.)).w_full().bg(border))
            .child(div().text_xs().font_semibold().text_color(muted).child("转换选项"))
            .child(
                Checkbox::new("opt-strip-nav")
                    .label("过滤 HTML 导航 / 页脚 / 侧栏")
                    .checked(self.settings.strip_nav)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.strip_nav = !this.settings.strip_nav;
                        let _ = this.settings.save();
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("opt-pdf-pages")
                    .label("PDF 输出保留分页注释标记")
                    .checked(self.settings.include_pdf_page_markers)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.include_pdf_page_markers =
                            !this.settings.include_pdf_page_markers;
                        let _ = this.settings.save();
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("opt-ppt-notes")
                    .label("PPTX 输出包含演讲者备注")
                    .checked(self.settings.include_speaker_notes)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.include_speaker_notes =
                            !this.settings.include_speaker_notes;
                        let _ = this.settings.save();
                        cx.notify();
                    })),
            )
            .child(div().h(px(1.)).w_full().bg(border))
            .child(
                v_flex()
                    .gap_1()
                    .p_3()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(border)
                    .bg(cx.theme().muted)
                    .child(div().text_xs().font_semibold().child("混合模式说明"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("HTML / DOCX / XLSX / PPTX / EPUB / CSV / JSON / ZIP / 文本 PDF 由纯 Rust 毫秒级处理；扫描 PDF、OCR、音视频、.msg 和 YouTube 自动回退本机 markitdown CLI。"),
                    ),
            );

        let main_area = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_4()
            .gap_3()
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(stat_card("检测格式", fmt_val, input_size_hint, None))
                    .child(stat_card(
                        "实际引擎",
                        engine_val,
                        if fallback_note.is_some() {
                            "已触发 CLI 兜底".to_string()
                        } else {
                            "直出结果".to_string()
                        },
                        Some(primary),
                    ))
                    .child(stat_card("耗时", time_val, "端到端处理".to_string(), None))
                    .child(stat_card(
                        "输出字符",
                        chars_val,
                        if warnings_count > 0 {
                            format!("{warnings_count} 条提示")
                        } else {
                            "无告警".to_string()
                        },
                        None,
                    )),
            )
            .when(fallback_note.is_some(), |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_2()
                        .gap_2()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(primary.opacity(0.35))
                        .bg(primary.opacity(0.08))
                        .text_xs()
                        .child(Icon::new(IconName::FileText).size(px(13.)).text_color(primary))
                        .child(format!(
                            "已自动回退到外部 markitdown CLI：{}",
                            fallback_note.unwrap_or_default()
                        )),
                )
            })
            .when(!warnings_list.is_empty(), |this| {
                let warn_color = cx.theme().yellow;
                this.child(
                    v_flex()
                        .w_full()
                        .px_3()
                        .py_2()
                        .gap_1()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(warn_color.opacity(0.4))
                        .bg(warn_color.opacity(0.08))
                        .children(warnings_list.into_iter().map(|w| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(format!("• {w}"))
                        })),
                )
            })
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
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(div().text_sm().font_semibold().child("Markdown 输出"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("可直接复制给 LLM 或保存为本地 .md 文件"),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("copy-md")
                                            .ghost()
                                            .small()
                                            .icon(IconName::Copy)
                                            .label("复制")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.copy_output_markdown(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("save-md")
                                            .ghost()
                                            .small()
                                            .icon(IconName::HardDrive)
                                            .label("保存 .md")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.save_output_markdown(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("clear-md")
                                            .ghost()
                                            .small()
                                            .label("清空")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.last_output = None;
                                                this.output_editor.update(cx, |s, cx| {
                                                    s.set_value("", window, cx);
                                                });
                                                this.status = "已清空输出。".into();
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(Textarea::new(&self.output_editor).h_full().w_full()),
                    ),
            );

        let resize_handle = div()
            .id("convert-sidebar-resize")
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
            .child(main_area)
    }
}
