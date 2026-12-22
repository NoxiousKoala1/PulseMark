use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::converter::ConvertError;
use crate::model::ConvertOptions;

#[derive(Clone, Debug)]
pub struct ExternalCliStatus {
    pub available: bool,
    pub path: Option<String>,
    pub detail: String,
}

/// Locate the `markitdown` CLI executable, honoring an explicit override first.
pub fn locate_markitdown_cli(custom_path: &str) -> Option<PathBuf> {
    let trimmed = custom_path.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
        return None;
    }

    // Search PATH
    if let Some(found) = find_in_path("markitdown") {
        return Some(found);
    }

    // Probe common Python user/pyenv script locations
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let py_dir = PathBuf::from(local).join("Programs").join("Python");
            if let Ok(entries) = std::fs::read_dir(py_dir) {
                for entry in entries.flatten() {
                    candidates.push(entry.path().join("Scripts").join("markitdown.exe"));
                }
            }
        }
        if let Some(roaming) = std::env::var_os("APPDATA") {
            let py_dir = PathBuf::from(roaming).join("Python");
            if let Ok(entries) = std::fs::read_dir(py_dir) {
                for entry in entries.flatten() {
                    candidates.push(entry.path().join("Scripts").join("markitdown.exe"));
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(&home).join(".local/bin/markitdown"));
            candidates.push(PathBuf::from(&home).join(".pyenv/shims/markitdown"));
        }
        candidates.push(PathBuf::from("/opt/pyenv/shims/markitdown"));
        candidates.push(PathBuf::from("/usr/local/bin/markitdown"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(target_os = "windows")]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{name}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

pub fn probe_external_cli(custom_path: &str) -> ExternalCliStatus {
    let Some(exe) = locate_markitdown_cli(custom_path) else {
        let detail = if custom_path.trim().is_empty() {
            "未检测到本机 markitdown CLI（可保持纯 Rust 模式使用，或安装 markitdown[all]）。"
                .to_string()
        } else {
            format!("指定路径不存在: {}", custom_path.trim())
        };
        return ExternalCliStatus {
            available: false,
            path: None,
            detail,
        };
    };

    match run_with_timeout(&exe, &["--version"], Duration::from_secs(10)) {
        Ok(out) => {
            let ver = out.trim();
            ExternalCliStatus {
                available: true,
                path: Some(exe.to_string_lossy().to_string()),
                detail: if ver.is_empty() {
                    "已检测到 markitdown CLI".to_string()
                } else {
                    format!("可用：{ver}")
                },
            }
        }
        Err(_) => {
            // Older markitdown builds don't support `--version`, probe `--help` instead.
            match run_with_timeout(&exe, &["--help"], Duration::from_secs(10)) {
                Ok(_) => ExternalCliStatus {
                    available: true,
                    path: Some(exe.to_string_lossy().to_string()),
                    detail: "可用（已通过 --help 探测）".to_string(),
                },
                Err(e) => ExternalCliStatus {
                    available: false,
                    path: Some(exe.to_string_lossy().to_string()),
                    detail: format!("检测到文件但无法执行：{e}"),
                },
            }
        }
    }
}

pub(crate) fn run_external_markitdown(
    source: &str,
    options: &ConvertOptions,
) -> Result<String, ConvertError> {
    let exe = locate_markitdown_cli(&options.external_cli_path).ok_or_else(|| {
        ConvertError::Failed(
            "未找到本机 markitdown CLI。请安装 `pip install \"markitdown[all]\"` 或在设置中指定路径。"
                .to_string(),
        )
    })?;
    let timeout = Duration::from_secs(options.external_timeout_secs.max(5));
    run_with_timeout(&exe, &[source], timeout).map_err(ConvertError::Failed)
}

fn run_with_timeout(exe: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 {} 失败: {e}", exe.display()))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|e| format!("读取进程输出失败: {e}"))?;
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if output.status.success() {
                    return Ok(stdout);
                }
                return Err(if stderr.is_empty() {
                    format!("markitdown 退出码 {:?}", output.status.code())
                } else {
                    stderr
                });
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("执行超时（>{} 秒）", timeout.as_secs()));
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("等待进程失败: {e}"));
            }
        }
    }
}
