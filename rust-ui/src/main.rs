#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::process;

#[cfg(feature = "gui")]
extern crate gpui_kit as gpui;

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
    use std::time::Duration;

    use chrono::Local;
    use gpui_kit::component::{
        ActiveTheme, Theme, ThemeMode, TitleBar,
        input::{InputEvent, InputState, TextareaState},
        select::{SelectEvent, SelectState},
        v_flex,
    };
    use gpui_kit::*;
    use smol::Timer;

    use pulsemark::backend::{
        WorkerEvent, collect_batch_files, spawn_batch_convert, spawn_probe_external,
        spawn_single_convert,
    };
    use pulsemark::model::{
        AppSettings, ConvertOutput, EngineMode, HistoryEntry, default_output_path_for,
    };

    use crate::ui::{apply_brand_theme, make_select};

    const APP_ICON_PNG: &[u8] = include_bytes!("../assets/pulsemark-icon.png");

    pub(crate) type StringSelect = Entity<SelectState<gpui_kit::component::select::SearchableVec<String>>>;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Page {
        Convert = 0,
        Batch = 1,
        History = 2,
        Settings = 3,
    }

    impl Page {
        pub(crate) const ALL: [Page; 3] = [Page::Convert, Page::Batch, Page::History];

        pub(crate) fn index(self) -> usize {
            self as usize
        }

        pub(crate) fn label(self) -> &'static str {
            match self {
                Page::Convert => "文档转换",
                Page::Batch => "批量转换",
                Page::History => "历史记录",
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

            Self {
                settings,
                _subscriptions: subs,
                app_icon,
                page: Page::Convert,
                previous_page: Page::Convert,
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
            }
        }

        pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
            if self.page != Page::Settings && page == Page::Settings {
                self.previous_page = self.page;
            }
            self.page = page;
            cx.notify();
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
            cx.notify();
        }

        pub(crate) fn pick_single_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "支持的文档",
                    &[
                        "pdf", "docx", "xlsx", "xls", "ods", "pptx", "epub", "html", "htm", "csv",
                        "tsv", "json", "xml", "zip", "txt", "md", "msg", "png", "jpg", "jpeg",
                        "mp3", "wav",
                    ],
                )
                .pick_file()
            {
                let text = path.to_string_lossy().to_string();
                self.source_input.update(cx, |s, cx| {
                    s.set_value(text.clone(), window, cx);
                });
                self.status = format!("已选择文件：{text}");
                cx.notify();
            }
        }

        pub(crate) fn pick_batch_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                let text = path.to_string_lossy().to_string();
                self.batch_dir_input.update(cx, |s, cx| {
                    s.set_value(text.clone(), window, cx);
                });
                self.status = format!("已选择批量目录：{text}");
                cx.notify();
            }
        }

        pub(crate) fn pick_export_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                let text = path.to_string_lossy().to_string();
                self.settings.export_dir = text.clone();
                self.export_dir_input.update(cx, |s, cx| {
                    s.set_value(text.clone(), window, cx);
                });
                let _ = self.settings.save();
                self.status = format!("已设置导出目录：{text}");
                cx.notify();
            }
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

            if let Some(target) = rfd::FileDialog::new()
                .set_file_name(&suggested)
                .add_filter("Markdown", &["md"])
                .save_file()
            {
                match fs::write(&target, text) {
                    Ok(()) => {
                        self.status = format!("已保存到：{}", target.display());
                    }
                    Err(e) => {
                        self.last_error = Some(format!("保存失败：{e}"));
                    }
                }
                cx.notify();
            }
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
            if let Some(md) = self.pending_output_sync.take() {
                self.output_editor.update(cx, |state, cx| {
                    state.set_value(md, window, cx);
                });
            }

            let content = match self.page {
                Page::Convert => self.render_convert_page(cx).into_any_element(),
                Page::Batch => self.render_batch_page(cx).into_any_element(),
                Page::History => self.render_history_page(cx).into_any_element(),
                Page::Settings => self.render_settings_page(window, cx).into_any_element(),
            };

            v_flex()
                .size_full()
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
