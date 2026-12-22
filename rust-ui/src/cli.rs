use std::fs;
use std::path::{Path, PathBuf};

use crate::backend::{collect_batch_files, resolve_batch_output_path};
use crate::converter::{self, external::probe_external_cli};
use crate::model::{
    AppSettings, BatchOutputMode, ConvertOptions, DEFAULT_BATCH_EXTENSIONS, EngineMode,
};

#[derive(Debug, Default)]
pub struct CliArgs {
    pub inputs: Vec<String>,
    pub output: Option<PathBuf>,
    pub to_stdout: bool,
    pub json_output: bool,
    pub recursive: bool,
    pub extensions: Option<String>,
    pub engine_mode: Option<EngineMode>,
    pub strip_nav: Option<bool>,
    pub external_cli: Option<String>,
    pub detect_only: bool,
    pub show_help: bool,
    pub show_version: bool,
    pub force_gui: bool,
}

pub fn parse_args(args: &[String]) -> Result<CliArgs, String> {
    let mut parsed = CliArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => parsed.show_help = true,
            "-V" | "--version" => parsed.show_version = true,
            "--gui" => parsed.force_gui = true,
            "--detect" => parsed.detect_only = true,
            "--stdout" => parsed.to_stdout = true,
            "--json" => parsed.json_output = true,
            "-r" | "--recursive" => parsed.recursive = true,
            "--strip-nav" => parsed.strip_nav = Some(true),
            "--keep-nav" => parsed.strip_nav = Some(false),
            "-o" | "--output" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "参数 -o/--output 需要提供输出路径。".to_string())?;
                parsed.output = Some(PathBuf::from(val));
            }
            "--engine" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "参数 --engine 需要提供 auto | builtin | external。".to_string())?;
                parsed.engine_mode = Some(
                    EngineMode::from_cli(val)
                        .ok_or_else(|| format!("不支持的引擎模式: {val}（可选 auto / builtin / external）"))?,
                );
            }
            "--ext" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "参数 --ext 需要提供逗号分隔的扩展名列表。".to_string())?;
                parsed.extensions = Some(val.clone());
            }
            "--external-cli" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "参数 --external-cli 需要提供 markitdown 可执行文件路径。".to_string())?;
                parsed.external_cli = Some(val.clone());
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("未知参数: {other}（使用 --help 查看用法）"));
            }
            other => parsed.inputs.push(other.to_string()),
        }
        i += 1;
    }
    Ok(parsed)
}

pub fn help_text() -> &'static str {
    "PulseMark — 混合模式文档转 Markdown 工具（Rust 原生 + 可选 markitdown CLI 兜底）

用法:
  pulsemark                          无参数启动桌面 GUI（需启用 gui feature）
  pulsemark <文件|目录|URL>... [选项]

选项:
  -o, --output <路径>                输出文件（单输入）或输出目录（目录/多输入）
  --stdout                           将转换结果直接输出到标准输出
  --json                             以 JSON 结构输出元信息与 Markdown
  --engine <auto|builtin|external>   引擎模式（默认 auto：Rust 优先，CLI 兜底）
  --strip-nav / --keep-nav           是否移除 HTML 的 nav/footer/aside（默认移除）
  -r, --recursive                    目录输入时递归扫描子目录
  --ext <pdf,docx,...>               目录批处理扩展名过滤
  --external-cli <路径>              手动指定本机 markitdown CLI 路径
  --detect                           检测本机外部 markitdown CLI 状态并退出
  --gui                              强制启动桌面 GUI
  -h, --help                         显示帮助
  -V, --version                      显示版本"
}

pub fn run_cli(args: &CliArgs) -> Result<i32, String> {
    if args.show_help {
        println!("{}", help_text());
        return Ok(0);
    }
    if args.show_version {
        println!("pulsemark {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }

    let settings = AppSettings::load();
    let mut options: ConvertOptions = settings.convert_options();
    if let Some(mode) = args.engine_mode {
        options.engine_mode = mode;
    }
    if let Some(strip) = args.strip_nav {
        options.strip_nav = strip;
    }
    if let Some(cli_path) = &args.external_cli {
        options.external_cli_path = cli_path.clone();
    }

    if args.detect_only {
        let status = probe_external_cli(&options.external_cli_path);
        if args.json_output {
            let payload = serde_json::json!({
                "available": status.available,
                "path": status.path,
                "detail": status.detail,
            });
            println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        } else {
            println!(
                "外部 markitdown CLI: {}\n路径: {}\n说明: {}",
                if status.available { "可用" } else { "不可用" },
                status.path.as_deref().unwrap_or("(未找到)"),
                status.detail
            );
        }
        return Ok(if status.available { 0 } else { 1 });
    }

    if args.inputs.is_empty() {
        return Err("请指定要转换的文件、目录或 URL，或使用 --help 查看用法。".to_string());
    }

    let mut failed = 0usize;
    let multiple_inputs = args.inputs.len() > 1;

    for input in &args.inputs {
        let path = Path::new(input);
        if !converter::is_url(input) && path.is_dir() {
            let ext_filter = args
                .extensions
                .as_deref()
                .unwrap_or(DEFAULT_BATCH_EXTENSIONS);
            let files = collect_batch_files(path, args.recursive, ext_filter);
            if files.is_empty() {
                eprintln!("目录 {} 中未找到匹配文件。", path.display());
                continue;
            }
            let (mode, target_dir) = if let Some(out) = &args.output {
                (BatchOutputMode::TargetDirectory, out.to_string_lossy().to_string())
            } else {
                (BatchOutputMode::AlongsideSource, String::new())
            };
            for file in files {
                let src_str = file.to_string_lossy().to_string();
                let out_path = resolve_batch_output_path(&file, path, mode, &target_dir);
                match converter::convert(&src_str, &options) {
                    Ok(res) => {
                        if let Some(parent) = out_path.parent() {
                            fs::create_dir_all(parent)
                                .map_err(|e| format!("无法创建目录 {}: {e}", parent.display()))?;
                        }
                        fs::write(&out_path, &res.markdown)
                            .map_err(|e| format!("写入 {} 失败: {e}", out_path.display()))?;
                        eprintln!(
                            "[OK] {} -> {} ({}, {} ms)",
                            src_str,
                            out_path.display(),
                            res.engine.label(),
                            res.duration_ms
                        );
                    }
                    Err(e) => {
                        failed += 1;
                        eprintln!("[ERR] {src_str}: {e}");
                    }
                }
            }
            continue;
        }

        match converter::convert(input, &options) {
            Ok(res) => {
                if args.json_output {
                    let json = serde_json::to_string_pretty(&res)
                        .map_err(|e| format!("JSON 输出失败: {e}"))?;
                    println!("{json}");
                } else if args.to_stdout || (args.output.is_none() && !multiple_inputs) {
                    println!("{}", res.markdown);
                    for w in &res.warnings {
                        eprintln!("[WARN] {w}");
                    }
                    if let Some(reason) = &res.fallback_reason {
                        eprintln!("[FALLBACK] {reason} -> {}", res.engine.label());
                    }
                } else {
                    let out_path = match &args.output {
                        Some(out) if multiple_inputs || out.is_dir() => {
                            let stem = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("output");
                            out.join(format!("{stem}.md"))
                        }
                        Some(out) => out.clone(),
                        None => path.with_extension("md"),
                    };
                    if let Some(parent) = out_path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("无法创建目录 {}: {e}", parent.display()))?;
                    }
                    fs::write(&out_path, &res.markdown)
                        .map_err(|e| format!("写入 {} 失败: {e}", out_path.display()))?;
                    eprintln!(
                        "[OK] {} -> {} ({}, {} ms, {} chars)",
                        input,
                        out_path.display(),
                        res.engine.label(),
                        res.duration_ms,
                        res.output_chars
                    );
                }
            }
            Err(e) => {
                failed += 1;
                eprintln!("[ERR] {input}: {e}");
            }
        }
    }

    Ok(if failed > 0 { 1 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_properly() {
        let args: Vec<String> = [
            "report.pdf",
            "-o",
            "out.md",
            "--engine",
            "builtin",
            "--keep-nav",
            "--json",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let parsed = parse_args(&args).unwrap();
        assert_eq!(parsed.inputs, vec!["report.pdf"]);
        assert_eq!(parsed.output, Some(PathBuf::from("out.md")));
        assert_eq!(parsed.engine_mode, Some(EngineMode::BuiltinOnly));
        assert_eq!(parsed.strip_nav, Some(false));
        assert!(parsed.json_output);
    }
}
