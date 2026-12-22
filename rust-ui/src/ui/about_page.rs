use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme, Icon, h_flex, scroll::ScrollableElement, tooltip::Tooltip, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::author_cards::{AuroraBlob, aurora_wave};
use crate::gui_app::PulseMarkApp;

impl PulseMarkApp {
    pub(crate) fn render_about_page(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let dark = cx.theme().mode.is_dark();
        let anim_t = self.about_anim_start.elapsed().as_secs_f32();
        let vp_w = f32::from(window.viewport_size().width);
        let content_w = (vp_w - 40.0).clamp(640.0, 1120.0);
        // Match PulseUART's crisp half-width left-aligned card proportions so it aligns with the grid.
        let card_w = (content_w - 12.0) / 2.0;
        let card_h = card_w * (192.0 / 720.0);
        let scale = card_w / 720.0;
        let ui_scale = (card_w / 440.0).clamp(0.95, 1.24);

        let (koala_source, nk_blobs, nk_waves): (
            Option<ImageSource>,
            &[AuroraBlob],
            Option<&[Arc<RenderImage>; 3]>,
        ) = if let Some(assets) = self.card_assets.as_ref().filter(|a| a.dark == dark) {
            (
                Some(assets.nk_overlay.clone().into()),
                &assets.nk_blobs,
                Some(&assets.nk_waves),
            )
        } else {
            (None, &[], None)
        };
        let nk_base: Hsla = if dark {
            gpui_kit::rgb(0x0f1116).into()
        } else {
            gpui_kit::rgb(0xf8f9fc).into()
        };
        let (btn_bg, btn_hover_bg, btn_border, btn_fg): (Hsla, Hsla, Hsla, Hsla) = if dark {
            (
                gpui_kit::rgba(0x0f172a88).into(),
                gpui_kit::rgba(0xffffff2e).into(),
                gpui_kit::rgba(0xffffff38).into(),
                gpui_kit::rgba(0xffffffe6).into(),
            )
        } else {
            (
                gpui_kit::rgba(0xffffffb8).into(),
                gpui_kit::rgba(0xffffffff).into(),
                gpui_kit::rgba(0x0f172a28).into(),
                gpui_kit::rgba(0x1e293be6).into(),
            )
        };
        let (pill_bg, pill_border, title_fg, role_fg, chip_bg, chip_bd, chip_fg): (
            Hsla,
            Hsla,
            Hsla,
            Hsla,
            Hsla,
            Hsla,
            Hsla,
        ) = if dark {
            (
                gpui_kit::rgba(0x0f172a80).into(),
                gpui_kit::rgba(0xffffff2e).into(),
                gpui_kit::rgb(0xf8fafc).into(),
                gpui_kit::rgb(0xe2e8f0).into(),
                gpui_kit::rgba(0x38bdf828).into(),
                gpui_kit::rgba(0x38bdf85e).into(),
                gpui_kit::rgb(0x7dd3fc).into(),
            )
        } else {
            (
                gpui_kit::rgba(0xffffffc8).into(),
                gpui_kit::rgba(0x0f172a1c).into(),
                gpui_kit::rgb(0x0f172a).into(),
                gpui_kit::rgb(0x1e293b).into(),
                gpui_kit::rgba(0x0067c01a).into(),
                gpui_kit::rgba(0x0067c042).into(),
                gpui_kit::rgb(0x005aa7).into(),
            )
        };

        let app_icon = self.app_icon.clone();
        let compact_h = 66.0_f32;
        let card_bg = cx.theme().background;
        let page_bg = cx.theme().muted;
        let card_border = cx.theme().border;
        let card_fg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let hover_repo_bg = cx.theme().muted.opacity(0.45);
        let icon_badge_bg = cx.theme().muted.opacity(0.65);

        let eased = self.about_card_expand.clamp(0.0, 1.0);
        let write_t = self.about_card_write.clamp(0.0, 1.0);
        let cur_h = compact_h + (card_h - compact_h) * eased;
        let cur_radius = 10.0 + 4.0 * eased;
        let compact_fade = 1.0 - (eased / 0.36).clamp(0.0, 1.0);
        let compact_opacity = compact_fade * compact_fade;
        let rich_opacity = ((eased - 0.05) / 0.70).clamp(0.0, 1.0);
        let rich_top = (cur_h - card_h) * 0.5;
        let show_rich = eased > 0.005;
        let has_overlay_mode = !nk_blobs.is_empty();

        let text_left_px = 178.0 * scale;
        let compact_badge_left = 172.0_f32;
        let name_full_w = (card_w - text_left_px - 28.0).max(200.0);
        let name_reveal_w = if write_t >= 0.999 {
            name_full_w
        } else {
            name_full_w * write_t
        };

        // Shared morphing capsule badge: [独立作者] -> [icon PulseMark | 独立作者]
        let badge_left = compact_badge_left + (text_left_px - compact_badge_left) * eased;
        let badge_top = 10.0 + (12.0 * ui_scale - 10.0) * eased;
        let badge_px = 6.0 + (8.0 - 6.0) * eased;
        let badge_py = 1.0 + (2.5 - 1.0) * eased;
        let prefix_full_w = 88.0 * ui_scale;
        let prefix_t = ((eased - 0.06) / 0.74).clamp(0.0, 1.0);
        let prefix_w = prefix_full_w * prefix_t;
        let prefix_opacity = ((eased - 0.14) / 0.60).clamp(0.0, 1.0);
        let badge_bg: Hsla = if show_rich && eased > 0.18 {
            pill_bg
        } else {
            card_bg
        };
        let badge_border: Hsla = if show_rich && eased > 0.18 {
            pill_border
        } else {
            card_border
        };
        let badge_role_fg: Hsla = if show_rich && eased > 0.18 {
            role_fg
        } else {
            muted
        };

        // Shared subtitle + staggered chips anchored to card bottom
        let sub_left = 58.0 + (text_left_px - 58.0) * eased;
        let sub_bottom = 10.0 + (12.0 * ui_scale - 10.0) * eased;
        let sub_fg = if show_rich && eased > 0.25 {
            role_fg
        } else {
            muted
        };
        let chips: &[&str] = &["Rust", "GPUI", "CLI"];

        // Shared-element morphing avatar
        let cur_avatar_size = 36.0 + (108.0 * scale - 36.0) * eased;
        let cur_avatar_left = 12.0 + (40.0 * scale - 12.0) * eased;
        let cur_avatar_top = (cur_h - cur_avatar_size) * 0.5;
        let avatar_border_color: Hsla = if show_rich && !dark {
            gpui_kit::rgba(0xffffffff).into()
        } else if dark {
            gpui_kit::rgba(0xffffff66).into()
        } else {
            card_border
        };

        let mask_t = 18.0_f32;
        let solo_card = div()
            .id("koala-card")
            .relative()
            .w(px(card_w))
            .h(px(cur_h))
            .flex_shrink_0()
            .rounded(px(cur_radius))
            .overflow_hidden()
            .bg(card_bg)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.settings.reduced_motion {
                    return;
                }
                if this.about_card_hovered != *hovered {
                    this.about_card_hovered = *hovered;
                    let now = Instant::now();
                    let intro_active = this.about_intro_started.is_some_and(|t| {
                        now.saturating_duration_since(t) < Duration::from_millis(2600)
                    });
                    let target = if intro_active || *hovered { 1.0 } else { 0.0 };
                    this.set_about_card_target(target, now);
                    this.ensure_about_anim_loop(cx);
                    cx.notify();
                }
            }))
            // Compact resting name
            .when(compact_opacity > 0.01, |this| {
                this.child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .left(px(58.))
                        .opacity(compact_opacity)
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(card_fg)
                                .child("NoxiousKoala1"),
                        ),
                )
            })
            // Expanded dynamic aurora + 3 wave ribbons + calligraphic handwriting reveal
            .when(show_rich, |this| {
                this.child(
                    div()
                        .absolute()
                        .top(px(rich_top))
                        .left_0()
                        .w(px(card_w))
                        .h(px(card_h))
                        .rounded(px(cur_radius))
                        .overflow_hidden()
                        .opacity(rich_opacity)
                        .when(!nk_blobs.is_empty(), |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .w(px(card_w))
                                    .h(px(card_h))
                                    .rounded(px(14.))
                                    .overflow_hidden()
                                    .bg(nk_base)
                                    .children(nk_blobs.iter().map(|blob| {
                                        let bx =
                                            blob.cx + blob.dx * aurora_wave(anim_t, blob.dx_period);
                                        let by =
                                            blob.cy + blob.dy * aurora_wave(anim_t, blob.dy_period);
                                        let br = blob.r
                                            * (1.0
                                                + blob.scale_delta
                                                    * aurora_wave(anim_t, blob.scale_period));
                                        let d = br * 2.0 * scale;
                                        let left = (bx - br) * scale;
                                        let top = (by - br) * scale;
                                        img(blob.image.clone())
                                            .absolute()
                                            .left(px(left))
                                            .top(px(top))
                                            .w(px(d))
                                            .h(px(d))
                                    }))
                                    .when_some(nk_waves, |this, wave_imgs| {
                                        let shift1 = -((anim_t / 8.5) % 1.0) * card_w;
                                        let shift2 = -((anim_t / 12.5 + 0.35) % 1.0) * card_w;
                                        let shift3 = -((anim_t / 16.0 + 0.65) % 1.0) * card_w;
                                        this.child(
                                            img(wave_imgs[0].clone())
                                                .absolute()
                                                .top_0()
                                                .left(px(shift1))
                                                .w(px(card_w * 2.0))
                                                .h(px(card_h)),
                                        )
                                        .child(
                                            img(wave_imgs[1].clone())
                                                .absolute()
                                                .top_0()
                                                .left(px(shift2))
                                                .w(px(card_w * 2.0))
                                                .h(px(card_h)),
                                        )
                                        .child(
                                            img(wave_imgs[2].clone())
                                                .absolute()
                                                .top_0()
                                                .left(px(shift3))
                                                .w(px(card_w * 2.0))
                                                .h(px(card_h)),
                                        )
                                    }),
                            )
                        })
                        .when_some(koala_source, |this, src| {
                            this.child(
                                img(src)
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .w(px(card_w))
                                    .h(px(card_h))
                                    .object_fit(ObjectFit::Contain)
                                    .rounded(px(14.)),
                            )
                        })
                        .when(has_overlay_mode, |this| {
                            this.child(
                                v_flex()
                                    .absolute()
                                    .top(px(12.0 * ui_scale))
                                    .bottom(px(12.0 * ui_scale))
                                    .left(px(text_left_px))
                                    .w(px(name_full_w))
                                    .justify_between()
                                    .child(div().h(px(22.0 * ui_scale)))
                                    .child(
                                        div()
                                            .w(px(name_reveal_w))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .pt(px(2.0 * ui_scale))
                                                    .pb(px(2.0 * ui_scale))
                                                    .font_family("Segoe Script")
                                                    .text_size(px(26.5 * ui_scale))
                                                    .line_height(px(26.5 * ui_scale * 1.05))
                                                    .whitespace_nowrap()
                                                    .font_bold()
                                                    .text_color(title_fg)
                                                    .child("NoxiousKoala1"),
                                            ),
                                    )
                                    .child(div().h(px(18.0 * ui_scale))),
                            )
                        }),
                )
            })
            // Shared-element avatar
            .child(
                div()
                    .absolute()
                    .left(px(cur_avatar_left))
                    .top(px(cur_avatar_top))
                    .size(px(cur_avatar_size))
                    .rounded_full()
                    .border_1()
                    .border_color(avatar_border_color)
                    .child(
                        img(self.avatar_koala.clone())
                            .size_full()
                            .rounded_full()
                            .object_fit(ObjectFit::Cover),
                    ),
            )
            // Expanding capsule badge
            .child(
                h_flex()
                    .absolute()
                    .left(px(badge_left))
                    .top(px(badge_top))
                    .items_center()
                    .px(px(badge_px))
                    .py(px(badge_py))
                    .rounded_full()
                    .border_1()
                    .bg(badge_bg)
                    .border_color(badge_border)
                    .when(prefix_w > 0.5, |this| {
                        this.child(
                            h_flex()
                                .w(px(prefix_w))
                                .flex_shrink_0()
                                .overflow_hidden()
                                .items_center()
                                .gap_1p5()
                                .pr(px(6.0 * prefix_t))
                                .opacity(prefix_opacity)
                                .child(
                                    img(app_icon.clone())
                                        .size(px(13.0 * ui_scale))
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0 * ui_scale))
                                        .font_semibold()
                                        .whitespace_nowrap()
                                        .text_color(title_fg)
                                        .child("PulseMark"),
                                )
                                .child(
                                    div()
                                        .w_px()
                                        .h(px(10.0 * ui_scale))
                                        .flex_shrink_0()
                                        .bg(pill_border),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(10.5 * ui_scale))
                            .font_medium()
                            .whitespace_nowrap()
                            .text_color(badge_role_fg)
                            .child("独立作者"),
                    ),
            )
            // Subtitle + staggered tech chips
            .child(
                h_flex()
                    .absolute()
                    .left(px(sub_left))
                    .bottom(px(sub_bottom))
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.5 * ui_scale))
                            .font_medium()
                            .whitespace_nowrap()
                            .text_color(sub_fg)
                            .child("项目发起 · 架构设计 · 核心引擎与界面"),
                    )
                    .children(chips.iter().enumerate().filter_map(|(i, chip)| {
                        let start = 0.40 + (i as f32) * 0.08;
                        let chip_opacity = ((eased - start) / 0.44).clamp(0.0, 1.0);
                        if chip_opacity <= 0.01 {
                            return None;
                        }
                        let chip_offset_y = (1.0 - chip_opacity) * 6.0;
                        Some(
                            div()
                                .mt(px(chip_offset_y))
                                .px(px(6.5 * ui_scale))
                                .py(px(1.5 * ui_scale))
                                .rounded_full()
                                .border_1()
                                .bg(chip_bg)
                                .border_color(chip_bd)
                                .text_size(px(9.5 * ui_scale))
                                .font_semibold()
                                .text_color(chip_fg)
                                .opacity(chip_opacity)
                                .child(*chip),
                        )
                    })),
            )
            // Anti-aliased SDF rounded-corner mask
            .child(
                div()
                    .absolute()
                    .top(px(-mask_t))
                    .left(px(-mask_t))
                    .right(px(-mask_t))
                    .bottom(px(-mask_t))
                    .rounded(px(cur_radius + mask_t))
                    .border(px(mask_t))
                    .border_color(page_bg),
            )
            // Outer crisp border
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(cur_radius))
                    .border_1()
                    .border_color(card_border),
            )
            // GitHub link button
            .child(
                div()
                    .id("koala-github")
                    .absolute()
                    .top(px(6. + (1.0 - eased) * 16.0))
                    .right(px(6. + (1.0 - eased) * 4.0))
                    .size(px(22.))
                    .rounded_full()
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if show_rich { btn_bg } else { card_bg })
                    .border_color(if show_rich { btn_border } else { card_border })
                    .text_color(if show_rich { btn_fg } else { muted })
                    .hover(move |s| {
                        if show_rich {
                            s.bg(btn_hover_bg)
                        } else {
                            s.text_color(card_fg).border_color(primary.opacity(0.5))
                        }
                    })
                    .tooltip(|window, cx| {
                        Tooltip::new("访问 GitHub：github.com/NoxiousKoala1").build(window, cx)
                    })
                    .on_click(|_, _, cx| {
                        cx.open_url("https://github.com/NoxiousKoala1");
                    })
                    .child(
                        Icon::new(IconName::ExternalLink)
                            .size(px(11.))
                            .text_color(if show_rich { btn_fg } else { muted }),
                    ),
            );

        let feature_card = |title: &'static str, lines: Vec<&'static str>, cx: &Context<Self>| {
            v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .gap_2()
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(div().text_sm().font_semibold().child(title))
                .children(lines.into_iter().map(|line| {
                    h_flex()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .mt(px(6.))
                                .size(px(5.))
                                .rounded_full()
                                .bg(cx.theme().primary)
                                .flex_shrink_0(),
                        )
                        .child(div().text_xs().text_color(muted).child(line))
                }))
        };

        let shortcut_chip = |key: &'static str, desc: &'static str| {
            h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .px(px(6.))
                        .py(px(1.5))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(card_border)
                        .bg(icon_badge_bg)
                        .font_family("Cascadia Mono")
                        .text_size(px(10.))
                        .text_color(card_fg)
                        .child(key),
                )
                .child(div().text_xs().text_color(muted).child(desc))
        };

        v_flex()
            .size_full()
            .min_h_0()
            .items_center()
            .px_4()
            .py_5()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w(px(content_w))
                    .flex_shrink_0()
                    .gap_3()
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_3()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .size(px(40.))
                                            .flex_shrink_0()
                                            .rounded(px(10.))
                                            .border_1()
                                            .border_color(card_border)
                                            .bg(card_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(img(app_icon.clone()).size(px(28.))),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_xl()
                                                            .font_semibold()
                                                            .child("PulseMark"),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("about-version-pill")
                                                            .px_2()
                                                            .py(px(1.5))
                                                            .rounded_full()
                                                            .border_1()
                                                            .border_color(primary.opacity(0.32))
                                                            .bg(primary.opacity(0.10))
                                                            .font_family("Cascadia Mono")
                                                            .text_size(px(11.))
                                                            .font_medium()
                                                            .text_color(primary)
                                                            .cursor_pointer()
                                                            .hover(move |s| {
                                                                s.bg(primary.opacity(0.18))
                                                                    .border_color(
                                                                        primary.opacity(0.55),
                                                                    )
                                                            })
                                                            .tooltip(|window, cx| {
                                                                Tooltip::new(
                                                                    "当前版本（点击前往 GitHub Releases 查看更新）",
                                                                )
                                                                .build(window, cx)
                                                            })
                                                            .on_click(|_, _, cx| {
                                                                cx.open_url("https://github.com/NoxiousKoala1/PulseMark/releases");
                                                            })
                                                            .child(concat!(
                                                                "v",
                                                                env!("CARGO_PKG_VERSION")
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(
                                                        "Rust + GPUI Kit 构建的混合模式文档转 Markdown 桌面工作台与 CLI",
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .id("open-repo-github")
                                    .flex_shrink_0()
                                    .px_3()
                                    .py_2()
                                    .gap_2p5()
                                    .items_center()
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(card_border)
                                    .bg(card_bg)
                                    .cursor_pointer()
                                    .hover(move |s| {
                                        s.border_color(primary.opacity(0.5))
                                            .bg(hover_repo_bg)
                                    })
                                    .tooltip(|window, cx| {
                                        Tooltip::new(
                                            "访问官方仓库：github.com/NoxiousKoala1/PulseMark",
                                        )
                                        .build(window, cx)
                                    })
                                    .on_click(|_, _, cx| {
                                        cx.open_url("https://github.com/NoxiousKoala1/PulseMark");
                                    })
                                    .child(
                                        div()
                                            .size(px(34.))
                                            .flex_shrink_0()
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(card_border)
                                            .bg(icon_badge_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Github)
                                                    .size(px(18.))
                                                    .text_color(card_fg),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_semibold()
                                                            .text_color(card_fg)
                                                            .child("GitHub 仓库"),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(5.))
                                                            .py(px(1.))
                                                            .rounded(px(4.))
                                                            .border_1()
                                                            .border_color(primary.opacity(0.28))
                                                            .bg(primary.opacity(0.10))
                                                            .text_size(px(9.5))
                                                            .font_medium()
                                                            .text_color(primary)
                                                            .child("GPL-3.0"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .font_family("Cascadia Mono")
                                                    .text_size(px(11.))
                                                    .text_color(muted)
                                                    .child("NoxiousKoala1/PulseMark"),
                                            ),
                                    )
                                    .child(
                                        Icon::new(IconName::ExternalLink)
                                            .size(px(14.))
                                            .text_color(muted),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_stretch()
                            .gap_3()
                            .child(feature_card(
                                "纯 Rust 引擎",
                                vec![
                                    "HTML / HTM / XHTML（可选过滤导航与页脚）",
                                    "DOCX / XLSX / XLS / ODS / PPTX / EPUB",
                                    "CSV / TSV / JSON / XML / RSS / Atom / ZIP",
                                    "文本 PDF 提取、GB18030 解码与网页抓取",
                                ],
                                cx,
                            ))
                            .child(feature_card(
                                "混合兜底与 CLI",
                                vec![
                                    "auto 模式遇扫描 PDF、OCR、音视频自动回退",
                                    "支持调用本机 Python markitdown CLI 兜底",
                                    "无参数启动 GUI，带参数切换高速命令行模式",
                                    "支持 --json、--detect、-r 递归批处理",
                                ],
                                cx,
                            ))
                            .child(feature_card(
                                "原生安全与打包",
                                vec![
                                    "异步原生文件/目录对话框，主线程零阻塞",
                                    "ZIP 递归深度、条目数与解压总量安全限制",
                                    "Windows +crt-static 静态链接，免装运行库",
                                    "本地保存配置、窗口位置与转换历史",
                                ],
                                cx,
                            )),
                    )
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .p_3()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .child(div().text_sm().font_semibold().child("快捷键与使用提示"))
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_4()
                                    .child(shortcut_chip("Ctrl+O", "选择文件 / 目录"))
                                    .child(shortcut_chip("Ctrl+Enter", "开始转换 / 批量转换"))
                                    .child(shortcut_chip("Ctrl+S", "保存 Markdown")),
                            )
                            .child(div().h(px(1.)).w_full().bg(card_border))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(
                                        "默认零依赖运行内置纯 Rust 转换引擎，毫秒级处理常见办公与网页格式；在 auto 模式下遇到扫描版 PDF、图片 OCR、音视频转写、.msg 邮件或 YouTube 字幕时，自动回退至本机安装的 markitdown CLI。",
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(
                                        "延续本人项目 AGY-markitdown 的转换工作流（可选调用上游 microsoft/markitdown CLI 兜底）；界面与动效体系复用本人参与的 PulseUART（本人负责其中部分外观/UI 及绝大部分动效）。所有图标与名片资源均已内嵌于单个原生 EXE。",
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().warning)
                                    .child(
                                        "提示：扫描件 OCR、音视频转写等兜底能力取决于本机 markitdown[all] 环境及相关插件配置；纯 Rust PDF 提取目前不按字号推断标题层级。",
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .mt_1()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_sm().font_semibold().child("作者"))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("悬停名片展开动态效果，点击右上角 ↗ 访问 GitHub"),
                                    ),
                            )
                            .child(h_flex().w_full().items_start().child(solo_card)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(
                                "PulseMark 由 NoxiousKoala1 独立开发维护，基于 GPUI Kit 原生组件构建。",
                            ),
                    ),
            )
    }
}
