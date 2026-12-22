#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::process;

#[cfg(feature = "gui")]
extern crate gpui_kit as gpui;

#[cfg(feature = "gui")]
mod author_cards;
#[cfg(feature = "gui")]
mod ui;

use pulsemark::cli;

#[cfg(target_os = "windows")]
unsafe extern "system" {
    fn AttachConsole(dw_process_id: u32) -> i32;
}

#[cfg(target_os = "windows")]
fn try_attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if !args.is_empty() {
        match cli::parse_args(&args) {
            Ok(parsed) if parsed.force_gui => {
                #[cfg(feature = "gui")]
                {
                    gui_app::run();
                    return;
                }
                #[cfg(not(feature = "gui"))]
                {
                    eprintln!("当前构建未启用 gui feature，请使用命令行模式或重新带 --features gui 构建。");
                    process::exit(1);
                }
            }
            Ok(parsed) => {
                #[cfg(target_os = "windows")]
                try_attach_parent_console();
                match cli::run_cli(&parsed) {
                    Ok(code) => process::exit(code),
                    Err(e) => {
                        eprintln!("错误: {e}");
                        process::exit(1);
                    }
                }
            }
            Err(e) => {
                #[cfg(target_os = "windows")]
                try_attach_parent_console();
                eprintln!("参数错误: {e}");
                process::exit(2);
            }
        }
    }

    #[cfg(feature = "gui")]
    gui_app::run();

    #[cfg(not(feature = "gui"))]
    {
        println!("{}", cli::help_text());
    }
}

#[cfg(feature = "gui")]
mod gui_app {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::{Duration, Instant};

    use chrono::Local;
    use gpui_kit::base::animation::{EffectTransition, ease_out_cubic};
    use gpui_kit::component::{
        ActiveTheme, Theme, ThemeMode, TitleBar,
        input::{InputEvent, InputState, TextareaState},
        select::{SelectEvent, SelectState},
        v_flex,
    };
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::*;
    use smol::Timer;

    use pulsemark::backend::{
        WorkerEvent, collect_batch_files, spawn_batch_convert, spawn_probe_external,
        spawn_single_convert,
    };
    use pulsemark::model::{
        AppSettings, ConvertOutput, EngineMode, HistoryEntry, SIDEBAR_W_MAX, SIDEBAR_W_MIN,
        default_output_path_for,
    };

    use crate::author_cards::{
        ABOUT_CARD_COLLAPSE_SECS, ABOUT_CARD_EXPAND_SECS, ABOUT_CARD_WRITE_COLLAPSE_SECS,
        ABOUT_CARD_WRITE_DELAY_SECS, ABOUT_CARD_WRITE_EXPAND_SECS, AVATAR_KOALA_JPG, AuroraBlob,
        AuthorCardAssets, KOALA_CARD_DARK_SVG, KOALA_CARD_LIGHT_SVG, ease_in_out_cubic,
        interpolate_card_expand, make_aurora_blob_svg, make_scrolling_wave_svg,
        strip_svg_aurora_layer,
    };
    use crate::ui::{apply_brand_theme, make_select};

    const APP_ICON_PNG: &[u8] = include_bytes!("../assets/pulsemark-icon.png");

    pub(crate) type StringSelect = Entity<SelectState<gpui_kit::component::select::SearchableVec<String>>>;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Page {
        Convert = 0,
        Batch = 1,
        History = 2,
        About = 3,
        Settings = 4,
    }

    impl Page {
        pub(crate) const ALL: [Page; 4] = [Page::Convert, Page::Batch, Page::History, Page::About];

        pub(crate) fn index(self) -> usize {
            self as usize
        }

        pub(crate) fn label(self) -> &'static str {
            match self {
                Page::Convert => "文档转换",
                Page::Batch => "批量转换",
                Page::History => "历史记录",
                Page::About => "关于",
                Page::Settings => "设置",
            }
        }
    }

    #[derive(Clone, Debug)]
    pub(crate) struct BatchRow {
        pub(crate) source: String,
        pub(crate) engine_label: String,
        pub(crate) duration_ms: u64,
        pub(crate) success: bool,
        pub(crate) message: String,
    }

    pub(crate) struct PulseMarkApp {
        pub(crate) settings: AppSettings,
        pub(crate) _subscriptions: Vec<Subscription>,
        pub(crate) app_icon: Arc<Image>,
        pub(crate) page: Page,
        pub(crate) previous_page: Page,
        pub(crate) page_epoch: u64,
        pub(crate) status: String,
        pub(crate) last_error: Option<String>,

        // Background worker channel
        events_tx: Sender<WorkerEvent>,
        events_rx: Receiver<WorkerEvent>,

        // External CLI probe status
        pub(crate) external_cli_available: Option<bool>,
        pub(crate) external_cli_detail: String,

        // Single conversion state
        pub(crate) source_input: Entity<InputState>,
        pub(crate) output_editor: Entity<TextareaState>,
        pub(crate) engine_select: StringSelect,
        pub(crate) converting: bool,
        pub(crate) last_output: Option<ConvertOutput>,
        pending_output_sync: Option<String>,
        pending_source_sync: Option<String>,
        pending_batch_dir_sync: Option<String>,
        pending_export_dir_sync: Option<String>,

        // Batch state
        pub(crate) batch_dir_input: Entity<InputState>,
        pub(crate) batch_ext_input: Entity<InputState>,
        pub(crate) batch_running: bool,
        pub(crate) batch_total: usize,
        pub(crate) batch_done: usize,
        pub(crate) batch_succeeded: usize,
        pub(crate) batch_failed: usize,
        pub(crate) batch_results: Vec<BatchRow>,

        // Settings inputs
        pub(crate) cli_path_input: Entity<InputState>,
        pub(crate) export_dir_input: Entity<InputState>,

        // About page animated solo author card
        pub(crate) avatar_koala: Arc<Image>,
        pub(crate) card_assets: Option<AuthorCardAssets>,
        pub(crate) card_assets_requested_dark: Option<bool>,
        pub(crate) about_anim_start: Instant,
        pub(crate) about_intro_started: Option<Instant>,
        pub(crate) about_card_hovered: bool,
        pub(crate) about_card_expand: f32,
        pub(crate) about_card_from: f32,
        pub(crate) about_card_target: f32,
        pub(crate) about_card_anim_start: Instant,
        pub(crate) about_card_duration: f32,
        pub(crate) about_card_write: f32,
        pub(crate) about_card_write_from: f32,
        pub(crate) about_card_write_target: f32,
        pub(crate) about_anim_loop_active: bool,

        // Interactive chrome state
        pub(crate) focus_handle: FocusHandle,
        pub(crate) sidebar_resizing: bool,
        pub(crate) sidebar_resize_hovered: bool,
        pub(crate) sidebar_resize_start_x: f32,
        pub(crate) sidebar_resize_start_w: f32,
        last_bounds_saved: Instant,
    }

    impl PulseMarkApp {
        pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let settings = AppSettings::load();
            Theme::change(
                if settings.dark_theme {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(window),
                cx,
            );
            apply_brand_theme(cx);

            let (events_tx, events_rx) = mpsc::channel();

            let source_input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("输入本地文件路径（如 D:\\report.pdf）或 https:// 链接")
            });
            let output_editor = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("转换后的 Markdown 将显示在这里…")
            });
            let engine_labels: Vec<String> = EngineMode::ALL
                .into_iter()
                .map(|m| m.label().to_string())
                .collect();
            let engine_select = make_select(
                engine_labels,
                settings.engine_mode.index(),
                window,
                cx,
            );

            let batch_dir_input = cx.new(|cx| {
                InputState::new(window, cx).placeholder("选择或输入需要批量转换的目录")
            });
            let batch_ext_input = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder("pdf,docx,xlsx,pptx,html");
                s.set_value(settings.batch_extensions.clone(), window, cx);
                s
            });
            let cli_path_input = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder("留空自动从 PATH / Python 目录查找");
                s.set_value(settings.external_cli_path.clone(), window, cx);
                s
            });
            let export_dir_input = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder("默认输出到源文件同目录");
                s.set_value(settings.export_dir.clone(), window, cx);
                s
            });

            let mut subs = Vec::new();
            subs.push(cx.subscribe(
                &engine_select,
                |this, _, event: &SelectEvent<gpui_kit::component::select::SearchableVec<String>>, cx| {
                    if let SelectEvent::Confirm(Some(label)) = event {
                        if let Some(idx) = EngineMode::ALL.iter().position(|m| m.label() == label.as_str()) {
                            this.settings.engine_mode = EngineMode::from_index(idx);
                            let _ = this.settings.save();
                            cx.notify();
                        }
                    }
                },
            ));
            subs.push(cx.subscribe(&batch_ext_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::Change) {
                    this.settings.batch_extensions = input.read(cx).value().to_string();
                    let _ = this.settings.save();
                }
            }));
            subs.push(cx.subscribe(&export_dir_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::Change) {
                    this.settings.export_dir = input.read(cx).value().to_string();
                    let _ = this.settings.save();
                }
            }));

            // Kick off background probe for external markitdown CLI
            spawn_probe_external(settings.external_cli_path.clone(), events_tx.clone());

            // Poll worker channel on a lightweight timer (mirrors PulseUART pattern)
            cx.spawn(async move |this, cx| {
                loop {
                    Timer::after(Duration::from_millis(60)).await;
                    let Ok(keep_going) = this.update(cx, |app, cx| {
                        app.drain_events(cx);
                        true
                    }) else {
                        break;
                    };
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();

            let app_icon = Arc::new(Image::from_bytes(ImageFormat::Png, APP_ICON_PNG.to_vec()));
            let focus_handle = cx.focus_handle();

            Self {
                settings,
                _subscriptions: subs,
                app_icon,
                page: Page::Convert,
                previous_page: Page::Convert,
                page_epoch: 0,
                status: "就绪。请选择文件或输入 URL 开始转换。".into(),
                last_error: None,
                events_tx,
                events_rx,
                external_cli_available: None,
                external_cli_detail: "正在探测本机 markitdown CLI…".into(),
                source_input,
                output_editor,
                engine_select,
                converting: false,
                last_output: None,
                pending_output_sync: None,
                pending_source_sync: None,
                pending_batch_dir_sync: None,
                pending_export_dir_sync: None,
                batch_dir_input,
                batch_ext_input,
                batch_running: false,
                batch_total: 0,
                batch_done: 0,
                batch_succeeded: 0,
                batch_failed: 0,
                batch_results: Vec::new(),
                cli_path_input,
                export_dir_input,
                avatar_koala: Arc::new(Image::from_bytes(
                    ImageFormat::Jpeg,
                    AVATAR_KOALA_JPG.to_vec(),
                )),
                card_assets: None,
                card_assets_requested_dark: None,
                about_anim_start: Instant::now(),
                about_intro_started: None,
                about_card_hovered: false,
                about_card_expand: 0.0,
                about_card_from: 0.0,
                about_card_target: 0.0,
                about_card_anim_start: Instant::now(),
                about_card_duration: ABOUT_CARD_EXPAND_SECS,
                about_card_write: 0.0,
                about_card_write_from: 0.0,
                about_card_write_target: 0.0,
                about_anim_loop_active: false,
                focus_handle,
                sidebar_resizing: false,
                sidebar_resize_hovered: false,
                sidebar_resize_start_x: 0.0,
                sidebar_resize_start_w: 330.0,
                last_bounds_saved: Instant::now(),
            }
        }

        pub(crate) fn set_about_card_target(&mut self, target: f32, now: Instant) {
            if (self.about_card_target - target).abs() < 0.001 {
                return;
            }
            let cur = self.about_card_expand;
            let base_secs = if target > cur {
                ABOUT_CARD_EXPAND_SECS
            } else {
                ABOUT_CARD_COLLAPSE_SECS
            };
            let dist = (target - cur).abs().max(0.35);
            self.about_card_from = cur;
            self.about_card_target = target;
            self.about_card_write_from = self.about_card_write;
            self.about_card_write_target = target;
            self.about_card_anim_start = now;
            self.about_card_duration = base_secs * dist;
        }

        pub(crate) fn ensure_about_anim_loop(&mut self, cx: &mut Context<Self>) {
            if self.about_anim_loop_active {
                return;
            }
            self.about_anim_loop_active = true;
            cx.spawn(async move |this, cx| {
                loop {
                    let next_delay = match this.update(cx, |this, cx| {
                        let now = Instant::now();
                        if this.page != Page::About || this.settings.reduced_motion {
                            this.about_card_hovered = false;
                            this.about_card_expand = 0.0;
                            this.about_card_from = 0.0;
                            this.about_card_target = 0.0;
                            this.about_card_write = 0.0;
                            this.about_card_write_from = 0.0;
                            this.about_card_write_target = 0.0;
                            this.about_anim_loop_active = false;
                            return None;
                        }

                        let intro_active = this.about_intro_started.is_some_and(|t| {
                            now.saturating_duration_since(t) < Duration::from_millis(2600)
                        });
                        let desired = if intro_active || this.about_card_hovered {
                            1.0
                        } else {
                            0.0
                        };
                        this.set_about_card_target(desired, now);

                        let mut transitioning = false;
                        let cur = this.about_card_expand;
                        let target = this.about_card_target;
                        let elapsed = now
                            .saturating_duration_since(this.about_card_anim_start)
                            .as_secs_f32();
                        if (target - cur).abs() > 0.0005 {
                            let dur = this.about_card_duration.max(0.05);
                            let u = (elapsed / dur).clamp(0.0, 1.0);
                            let next = interpolate_card_expand(this.about_card_from, target, u);
                            this.about_card_expand =
                                if (target - next).abs() <= 0.0008 || u >= 1.0 {
                                    target
                                } else {
                                    next
                                };
                            if (target - this.about_card_expand).abs() > 0.0005 {
                                transitioning = true;
                            }
                        }

                        let w_cur = this.about_card_write;
                        let w_target = this.about_card_write_target;
                        if (w_target - w_cur).abs() > 0.0005 {
                            let w_from = this.about_card_write_from;
                            let (w_delay, w_dur) = if w_target > w_from {
                                (ABOUT_CARD_WRITE_DELAY_SECS, ABOUT_CARD_WRITE_EXPAND_SECS)
                            } else {
                                (0.0, ABOUT_CARD_WRITE_COLLAPSE_SECS)
                            };
                            let u_w = ((elapsed - w_delay) / w_dur.max(0.05)).clamp(0.0, 1.0);
                            let eased_w = ease_in_out_cubic(u_w);
                            let w_next = w_from + (w_target - w_from) * eased_w;
                            this.about_card_write =
                                if (w_target - w_next).abs() <= 0.0008 || u_w >= 1.0 {
                                    w_target
                                } else {
                                    w_next
                                };
                            if (w_target - this.about_card_write).abs() > 0.0005 {
                                transitioning = true;
                            }
                        }

                        let expanded = this.about_card_expand > 0.002;
                        let aurora_live = this.card_assets.is_some() && expanded;
                        if transitioning || aurora_live || intro_active {
                            cx.notify();
                        }

                        if transitioning {
                            Some(Duration::from_millis(16))
                        } else if aurora_live || intro_active {
                            Some(Duration::from_millis(66))
                        } else {
                            this.about_anim_loop_active = false;
                            None
                        }
                    }) {
                        Ok(delay) => delay,
                        Err(_) => break,
                    };
                    let Some(delay) = next_delay else {
                        break;
                    };
                    Timer::after(delay).await;
                }
            })
            .detach();
        }

        pub(crate) fn ensure_about_card_assets(&mut self, dark: bool, cx: &mut Context<Self>) {
            if self.card_assets.as_ref().is_some_and(|a| a.dark == dark)
                || self.card_assets_requested_dark == Some(dark)
            {
                return;
            }
            self.card_assets_requested_dark = Some(dark);
            let svg_renderer = cx.svg_renderer();
            cx.spawn(async move |this, cx| {
                let rendered = cx
                    .background_executor()
                    .spawn(async move {
                        let render_overlay = |raw: &[u8]| -> Option<Arc<RenderImage>> {
                            let stripped = strip_svg_aurora_layer(raw)?;
                            svg_renderer.render_single_frame(&stripped, 0.5).ok()
                        };
                        let build_blob = |color: &str,
                                          stops: [(&str, &str); 4],
                                          cx: f32,
                                          cy: f32,
                                          r: f32,
                                          dx: f32,
                                          dx_period: f32,
                                          dy: f32,
                                          dy_period: f32,
                                          scale_delta: f32,
                                          scale_period: f32|
                         -> Option<AuroraBlob> {
                            let bytes = make_aurora_blob_svg(color, stops);
                            let image = svg_renderer.render_single_frame(&bytes, 0.25).ok()?;
                            Some(AuroraBlob {
                                image,
                                cx,
                                cy,
                                r,
                                dx,
                                dx_period,
                                dy,
                                dy_period,
                                scale_delta,
                                scale_period,
                            })
                        };
                        let render_wave =
                            |color: &str, opacity: &str, sw: &str, by: f32, amp: f32, ph: f32| {
                                let bytes = make_scrolling_wave_svg(color, opacity, sw, by, amp, ph);
                                svg_renderer.render_single_frame(&bytes, 0.5).ok()
                            };
                        let (nk_overlay, nk_blobs, nk_waves) = if dark {
                            (
                                render_overlay(KOALA_CARD_DARK_SVG)?,
                                vec![
                                    build_blob("#3b82f6", [("0", "0.78"), (".38", "0.54"), (".72", "0.19"), ("1", "0")], 140., 110., 185., 260., 5.2, -46., 4.2, 0.22, 6.0)?,
                                    build_blob("#7c3aed", [("0", "0.68"), (".38", "0.46"), (".72", "0.16"), ("1", "0")], 580., 68., 195., -250., 5.8, 56., 4.7, 0.20, 6.6)?,
                                    build_blob("#14b8a6", [("0", "0.60"), (".38", "0.42"), (".72", "0.15"), ("1", "0")], 380., 176., 170., 220., 6.1, -68., 5.0, 0.22, 6.2)?,
                                    build_blob("#38bdf8", [("0", "0.56"), (".38", "0.38"), (".72", "0.13"), ("1", "0")], 520., 20., 155., -220., 4.8, 62., 4.4, 0.24, 5.5)?,
                                ],
                                [
                                    render_wave("#60a5fa", "0.44", "2.2", 156., 14., 0.0)?,
                                    render_wave("#a78bfa", "0.32", "1.6", 168., 10., 1.8)?,
                                    render_wave("#22d3ee", "0.24", "1.4", 146., 12., 3.4)?,
                                ],
                            )
                        } else {
                            (
                                render_overlay(KOALA_CARD_LIGHT_SVG)?,
                                vec![
                                    build_blob("#4f8ef7", [("0", "0.66"), (".38", "0.46"), (".72", "0.16"), ("1", "0")], 140., 110., 185., 260., 5.2, -46., 4.2, 0.22, 6.0)?,
                                    build_blob("#8b5cf6", [("0", "0.54"), (".38", "0.38"), (".72", "0.14"), ("1", "0")], 580., 68., 195., -250., 5.8, 56., 4.7, 0.20, 6.6)?,
                                    build_blob("#2dd4bf", [("0", "0.52"), (".38", "0.36"), (".72", "0.13"), ("1", "0")], 380., 176., 170., 220., 6.1, -68., 5.0, 0.22, 6.2)?,
                                    build_blob("#38bdf8", [("0", "0.48"), (".38", "0.34"), (".72", "0.12"), ("1", "0")], 520., 20., 155., -220., 4.8, 62., 4.4, 0.24, 5.5)?,
                                ],
                                [
                                    render_wave("#0067c0", "0.30", "2.2", 156., 14., 0.0)?,
                                    render_wave("#6366f1", "0.22", "1.6", 168., 10., 1.8)?,
                                    render_wave("#06b6d4", "0.20", "1.4", 146., 12., 3.4)?,
                                ],
                            )
                        };
                        Some(AuthorCardAssets {
                            dark,
                            nk_overlay,
                            nk_blobs,
                            nk_waves,
                        })
                    })
                    .await;
                if let Some(assets) = rendered {
                    let _ = this.update(cx, |this, cx| {
                        if this.page == Page::About && this.settings.dark_theme == dark {
                            this.card_assets = Some(assets);
                            this.ensure_about_anim_loop(cx);
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }

        pub(crate) fn save_window_bounds_if_changed(&mut self, window: &Window) {
            if self.last_bounds_saved.elapsed() < Duration::from_millis(800) {
                return;
            }
            let max = window.is_maximized();
            let b = window.bounds();
            let (x, y, w, h) = (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            );
            let changed = self.settings.window_maximized != max
                || self.settings.window_x.is_none_or(|v| (v - x).abs() > 2.0)
                || self.settings.window_y.is_none_or(|v| (v - y).abs() > 2.0)
                || self.settings.window_w.is_none_or(|v| (v - w).abs() > 2.0)
                || self.settings.window_h.is_none_or(|v| (v - h).abs() > 2.0);
            if changed && w >= 960.0 && h >= 620.0 {
                self.settings.window_maximized = max;
                if !max {
                    self.settings.window_x = Some(x);
                    self.settings.window_y = Some(y);
                    self.settings.window_w = Some(w);
                    self.settings.window_h = Some(h);
                }
                self.last_bounds_saved = Instant::now();
                let _ = self.settings.save();
            }
        }

        pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
            if self.page != page {
                if self.page != Page::Settings && page == Page::Settings {
                    self.previous_page = self.page;
                }
                self.page = page;
                self.page_epoch = self.page_epoch.wrapping_add(1);
                if page == Page::About {
                    if self.settings.reduced_motion {
                        self.about_intro_started = Some(Instant::now());
                        self.about_card_hovered = false;
                        self.about_card_expand = 0.0;
                        self.about_card_from = 0.0;
                        self.about_card_target = 0.0;
                        self.about_card_write = 0.0;
                        self.about_card_write_from = 0.0;
                        self.about_card_write_target = 0.0;
                        self.card_assets = None;
                        self.card_assets_requested_dark = None;
                    } else {
                        let now = Instant::now();
                        if self.about_intro_started.is_none() {
                            self.about_intro_started = Some(now);
                            self.about_card_expand = 0.0;
                            self.about_card_from = 0.0;
                            self.about_card_target = 0.0;
                            self.about_card_write = 0.0;
                            self.about_card_write_from = 0.0;
                            self.about_card_write_target = 0.0;
                        }
                        self.ensure_about_card_assets(self.settings.dark_theme, cx);
                        self.ensure_about_anim_loop(cx);
                    }
                } else {
                    self.about_card_hovered = false;
                    self.about_card_expand = 0.0;
                    self.about_card_from = 0.0;
                    self.about_card_target = 0.0;
                    self.about_card_write = 0.0;
                    self.about_card_write_from = 0.0;
                    self.about_card_write_target = 0.0;
                    self.card_assets = None;
                    self.card_assets_requested_dark = None;
                }
                cx.notify();
            }
        }

        pub(crate) fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            self.settings.dark_theme = !cx.theme().mode.is_dark();
            Theme::change(
                if self.settings.dark_theme {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(window),
                cx,
            );
            apply_brand_theme(cx);
            let _ = self.settings.save();
            if self.page == Page::About {
                self.card_assets = None;
                self.card_assets_requested_dark = None;
                if !self.settings.reduced_motion {
                    self.ensure_about_card_assets(self.settings.dark_theme, cx);
                    self.ensure_about_anim_loop(cx);
                }
            }
            cx.notify();
        }

        pub(crate) fn pick_single_file(&mut self, cx: &mut Context<Self>) {
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("选择文件".into()),
            });
            cx.spawn(async move |this, cx| {
                let Ok(result) = rx.await else {
                    return;
                };
                let _ = this.update(cx, |app, cx| match result {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            let text = path.to_string_lossy().to_string();
                            app.pending_source_sync = Some(text.clone());
                            app.status = format!("已选择文件：{text}");
                            cx.notify();
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        app.last_error = Some(format!("打开文件选择器失败：{e}"));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        pub(crate) fn pick_batch_folder(&mut self, cx: &mut Context<Self>) {
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some("选择目录".into()),
            });
            cx.spawn(async move |this, cx| {
                let Ok(result) = rx.await else {
                    return;
                };
                let _ = this.update(cx, |app, cx| match result {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            let text = path.to_string_lossy().to_string();
                            app.pending_batch_dir_sync = Some(text.clone());
                            app.status = format!("已选择批量目录：{text}");
                            cx.notify();
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        app.last_error = Some(format!("打开文件夹选择器失败：{e}"));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        pub(crate) fn pick_export_folder(&mut self, cx: &mut Context<Self>) {
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some("选择目录".into()),
            });
            cx.spawn(async move |this, cx| {
                let Ok(result) = rx.await else {
                    return;
                };
                let _ = this.update(cx, |app, cx| match result {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            let text = path.to_string_lossy().to_string();
                            app.settings.export_dir = text.clone();
                            app.pending_export_dir_sync = Some(text.clone());
                            let _ = app.settings.save();
                            app.status = format!("已设置导出目录：{text}");
                            cx.notify();
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        app.last_error = Some(format!("打开导出目录选择器失败：{e}"));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        pub(crate) fn start_single_convert(&mut self, cx: &mut Context<Self>) {
            let source = self.source_input.read(cx).value().trim().to_string();
            if source.is_empty() {
                self.last_error = Some("请先输入或选择要转换的文件路径 / 网页 URL。".into());
                cx.notify();
                return;
            }
            self.last_error = None;
            self.converting = true;
            self.status = format!("正在转换：{source}");
            let options = self.settings.convert_options();
            spawn_single_convert(source, options, self.events_tx.clone());
            cx.notify();
        }

        pub(crate) fn start_batch_convert(&mut self, cx: &mut Context<Self>) {
            let dir_str = self.batch_dir_input.read(cx).value().trim().to_string();
            if dir_str.is_empty() {
                self.last_error = Some("请先选择需要批量转换的目录。".into());
                cx.notify();
                return;
            }
            let dir = PathBuf::from(&dir_str);
            if !dir.is_dir() {
                self.last_error = Some(format!("目录不存在：{dir_str}"));
                cx.notify();
                return;
            }
            let ext_raw = self.batch_ext_input.read(cx).value().to_string();
            self.settings.batch_extensions = ext_raw.clone();
            let _ = self.settings.save();

            let files = collect_batch_files(&dir, self.settings.batch_recursive, &ext_raw);
            if files.is_empty() {
                self.last_error = Some("该目录下未找到匹配扩展名的文件。".into());
                cx.notify();
                return;
            }

            self.last_error = None;
            self.batch_running = true;
            self.batch_total = files.len();
            self.batch_done = 0;
            self.batch_succeeded = 0;
            self.batch_failed = 0;
            self.batch_results.clear();
            self.status = format!("正在批量转换 {} 个文件…", files.len());

            let options = self.settings.convert_options();
            spawn_batch_convert(
                dir,
                files,
                self.settings.batch_output_mode,
                self.settings.export_dir.clone(),
                options,
                self.events_tx.clone(),
            );
            cx.notify();
        }

        pub(crate) fn copy_output_markdown(&mut self, cx: &mut Context<Self>) {
            let text = self.output_editor.read(cx).value().to_string();
            if text.is_empty() {
                self.status = "当前没有可复制的内容。".into();
                cx.notify();
                return;
            }
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.status = "已将 Markdown 复制到剪贴板。".into();
            cx.notify();
        }

        pub(crate) fn save_output_markdown(&mut self, cx: &mut Context<Self>) {
            let text = self.output_editor.read(cx).value().to_string();
            if text.is_empty() {
                self.status = "当前没有可保存的内容。".into();
                cx.notify();
                return;
            }
            let suggested = self
                .last_output
                .as_ref()
                .map(|o| {
                    let p = PathBuf::from(&o.source);
                    if pulsemark::converter::is_url(&o.source) {
                        "output.md".to_string()
                    } else {
                        default_output_path_for(&p)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("output.md")
                            .to_string()
                    }
                })
                .unwrap_or_else(|| "output.md".to_string());

            let initial_dir = self
                .last_output
                .as_ref()
                .filter(|o| !pulsemark::converter::is_url(&o.source))
                .and_then(|o| PathBuf::from(&o.source).parent().map(|p| p.to_path_buf()))
                .filter(|p| p.is_dir())
                .or_else(|| {
                    let configured = self.settings.export_dir.trim();
                    if configured.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(configured))
                    }
                    .filter(|p| p.is_dir())
                })
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));

            let rx = cx.prompt_for_new_path(&initial_dir, Some(&suggested));
            cx.spawn(async move |this, cx| {
                let Ok(result) = rx.await else {
                    return;
                };
                let _ = this.update(cx, |app, cx| match result {
                    Ok(Some(target)) => {
                        let target = if target.extension().is_none() {
                            target.with_extension("md")
                        } else {
                            target
                        };
                        match fs::write(&target, text) {
                            Ok(()) => {
                                app.status = format!("已保存到：{}", target.display());
                            }
                            Err(e) => {
                                app.last_error = Some(format!("保存失败：{e}"));
                            }
                        }
                        cx.notify();
                    }
                    Ok(None) => {}
                    Err(e) => {
                        app.last_error = Some(format!("打开保存对话框失败：{e}"));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        pub(crate) fn save_cli_path_and_probe(&mut self, cx: &mut Context<Self>) {
            let path = self.cli_path_input.read(cx).value().trim().to_string();
            self.settings.external_cli_path = path.clone();
            let _ = self.settings.save();
            self.external_cli_available = None;
            self.external_cli_detail = "正在探测…".into();
            spawn_probe_external(path, self.events_tx.clone());
            cx.notify();
        }

        pub(crate) fn load_source_into_editor(
            &mut self,
            source: String,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.source_input.update(cx, |s, cx| {
                s.set_value(source.clone(), window, cx);
            });
            self.set_page(Page::Convert, cx);
            self.status = format!("已载入：{source}");
            cx.notify();
        }

        fn drain_events(&mut self, cx: &mut Context<Self>) {
            let mut changed = false;
            while let Ok(ev) = self.events_rx.try_recv() {
                changed = true;
                match ev {
                    WorkerEvent::SingleStarted { source } => {
                        self.status = format!("正在转换：{source}");
                    }
                    WorkerEvent::SingleFinished { result } => {
                        self.converting = false;
                        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                        match result {
                            Ok(out) => {
                                self.status = format!(
                                    "转换完成：{}（{}，{} ms）",
                                    out.detected_format.to_uppercase(),
                                    out.engine.label(),
                                    out.duration_ms
                                );
                                self.pending_output_sync = Some(out.markdown.clone());
                                self.settings.push_history(HistoryEntry {
                                    timestamp: now,
                                    source: out.source.clone(),
                                    output_path: None,
                                    detected_format: out.detected_format.clone(),
                                    engine: out.engine,
                                    duration_ms: out.duration_ms,
                                    output_chars: out.output_chars,
                                    success: true,
                                    message: format!("{} 字符", out.output_chars),
                                });
                                let _ = self.settings.save();
                                self.last_output = Some(out);
                            }
                            Err(err) => {
                                let src = self.source_input.read(cx).value().to_string();
                                self.last_error = Some(err.clone());
                                self.status = "转换失败。".into();
                                self.settings.push_history(HistoryEntry {
                                    timestamp: now,
                                    source: src,
                                    output_path: None,
                                    detected_format: "error".into(),
                                    engine: pulsemark::model::EngineUsed::BuiltinRust,
                                    duration_ms: 0,
                                    output_chars: 0,
                                    success: false,
                                    message: err,
                                });
                                let _ = self.settings.save();
                            }
                        }
                    }
                    WorkerEvent::BatchStarted { total } => {
                        self.batch_total = total;
                    }
                    WorkerEvent::BatchItemDone {
                        index: _,
                        source,
                        output_path: _,
                        engine_label,
                        duration_ms,
                        success,
                        message,
                    } => {
                        self.batch_done += 1;
                        if success {
                            self.batch_succeeded += 1;
                        } else {
                            self.batch_failed += 1;
                        }
                        self.batch_results.push(BatchRow {
                            source,
                            engine_label,
                            duration_ms,
                            success,
                            message,
                        });
                        self.status = format!(
                            "批量转换进度：{} / {}",
                            self.batch_done, self.batch_total
                        );
                    }
                    WorkerEvent::BatchFinished { succeeded, failed } => {
                        self.batch_running = false;
                        self.status = format!("批量转换完成：成功 {succeeded}，失败 {failed}。");
                    }
                    WorkerEvent::ExternalProbeDone(status) => {
                        self.external_cli_available = Some(status.available);
                        self.external_cli_detail = match status.path {
                            Some(p) => format!("{}（{p}）", status.detail),
                            None => status.detail,
                        };
                    }
                }
            }
            if changed {
                cx.notify();
            }
        }
    }

    impl Render for PulseMarkApp {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if let Some(src) = self.pending_source_sync.take() {
                self.source_input.update(cx, |state, cx| {
                    state.set_value(src, window, cx);
                });
            }
            if let Some(dir) = self.pending_batch_dir_sync.take() {
                self.batch_dir_input.update(cx, |state, cx| {
                    state.set_value(dir, window, cx);
                });
            }
            if let Some(dir) = self.pending_export_dir_sync.take() {
                self.export_dir_input.update(cx, |state, cx| {
                    state.set_value(dir, window, cx);
                });
            }
            if let Some(md) = self.pending_output_sync.take() {
                self.output_editor.update(cx, |state, cx| {
                    state.set_value(md, window, cx);
                });
            }

            self.save_window_bounds_if_changed(window);

            let page = match self.page {
                Page::Convert => self.render_convert_page(cx).into_any_element(),
                Page::Batch => self.render_batch_page(cx).into_any_element(),
                Page::History => self.render_history_page(cx).into_any_element(),
                Page::About => self.render_about_page(window, cx).into_any_element(),
                Page::Settings => self.render_settings_page(window, cx).into_any_element(),
            };
            let content: AnyElement = if self.settings.reduced_motion {
                v_flex().size_full().min_h_0().child(page).into_any_element()
            } else {
                EffectTransition::new(Duration::from_millis(240))
                    .ease(ease_out_cubic)
                    .slide_y(px(8.), px(0.))
                    .fade(0.0, 1.0)
                    .apply(
                        v_flex().size_full().min_h_0().child(page),
                        ("page-transition", self.page_epoch),
                    )
                    .into_any_element()
            };

            v_flex()
                .size_full()
                .track_focus(&self.focus_handle)
                .when(self.sidebar_resizing, |this| this.cursor_col_resize())
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                    if !this.sidebar_resizing {
                        return;
                    }
                    let vp_w = f32::from(window.viewport_size().width);
                    let max_w = (vp_w - 420.0).clamp(SIDEBAR_W_MIN, SIDEBAR_W_MAX);
                    let delta = f32::from(event.position.x) - this.sidebar_resize_start_x;
                    this.settings.sidebar_width =
                        (this.sidebar_resize_start_w + delta).clamp(SIDEBAR_W_MIN, max_w);
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.sidebar_resizing {
                            this.sidebar_resizing = false;
                            let _ = this.settings.save();
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.sidebar_resizing {
                            this.sidebar_resizing = false;
                            let _ = this.settings.save();
                            cx.notify();
                        }
                    }),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let mods = event.keystroke.modifiers;
                    if mods.control && !mods.alt {
                        match event.keystroke.key.as_str() {
                            "enter" => match this.page {
                                Page::Convert if !this.converting => this.start_single_convert(cx),
                                Page::Batch if !this.batch_running => this.start_batch_convert(cx),
                                _ => {}
                            },
                            "o" | "O" => match this.page {
                                Page::Convert => this.pick_single_file(cx),
                                Page::Batch => this.pick_batch_folder(cx),
                                _ => {}
                            },
                            "s" | "S" => {
                                if this.page == Page::Convert {
                                    this.save_output_markdown(cx);
                                }
                            }
                            _ => {}
                        }
                    }
                }))
                .bg(cx.theme().muted)
                .text_color(cx.theme().foreground)
                .child(self.render_title_bar(cx))
                .child(self.render_error_banner(cx))
                .child(self.render_nav_bar(cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_hidden()
                        .child(content),
                )
                .child(self.render_status_bar(cx))
        }
    }

    pub fn run() {
        gpui_kit::application()
            .with_assets(gpui_kit::assets::Assets)
            .run(|cx| {
                gpui_kit::init(cx);
                let mut window_options = TitleBar::window_options();
                if let Some(titlebar) = window_options.titlebar.as_mut() {
                    titlebar.title = Some("PulseMark".into());
                }
                let saved = AppSettings::load();
                let default_size = size(px(1200.), px(780.));
                let initial_bounds =
                    match (saved.window_x, saved.window_y, saved.window_w, saved.window_h) {
                        (Some(x), Some(y), Some(w), Some(h))
                            if w >= 960.0 && h >= 620.0 && w <= 7680.0 && h <= 4320.0 =>
                        {
                            let b = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
                            if saved.window_maximized {
                                WindowBounds::Maximized(b)
                            } else {
                                WindowBounds::Windowed(b)
                            }
                        }
                        _ => WindowBounds::centered(None, default_size, cx),
                    };
                window_options.window_bounds = Some(initial_bounds);
                window_options.window_min_size = Some(size(px(960.), px(620.)));
                gpui_kit::open_window(window_options, cx, |window, cx| {
                    cx.new(|cx| PulseMarkApp::new(window, cx))
                })
                .detach_and_log_err(cx);
            });
    }
}
