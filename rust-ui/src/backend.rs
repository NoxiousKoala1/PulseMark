use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;

use crate::converter::{self, external::ExternalCliStatus};
use crate::model::{BatchOutputMode, ConvertOptions, ConvertOutput, default_output_path_for, parse_extensions};

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    SingleStarted {
        source: String,
    },
    SingleFinished {
        result: Result<ConvertOutput, String>,
    },
    BatchStarted {
        total: usize,
    },
    BatchItemDone {
        index: usize,
        source: String,
        output_path: Option<String>,
        engine_label: String,
        duration_ms: u64,
        success: bool,
        message: String,
    },
    BatchFinished {
        succeeded: usize,
        failed: usize,
    },
    ExternalProbeDone(ExternalCliStatus),
}

pub fn collect_batch_files(dir: &Path, recursive: bool, extensions_raw: &str) -> Vec<PathBuf> {
    let allowed = parse_extensions(extensions_raw);
    let mut out = Vec::new();
    collect_dir(dir, recursive, &allowed, &mut out);
    out.sort();
    out
}

fn collect_dir(dir: &Path, recursive: bool, allowed: &[String], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if recursive {
                collect_dir(&path, true, allowed, out);
            }
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if allowed.is_empty() || allowed.iter().any(|a| a == &ext) {
                out.push(path);
            }
        }
    }
}

pub fn resolve_batch_output_path(
    input: &Path,
    base_dir: &Path,
    mode: BatchOutputMode,
    target_dir: &str,
) -> PathBuf {
    match mode {
        BatchOutputMode::AlongsideSource => default_output_path_for(input),
        BatchOutputMode::TargetDirectory if !target_dir.trim().is_empty() => {
            let rel = input.strip_prefix(base_dir).unwrap_or(input);
            Path::new(target_dir.trim()).join(rel).with_extension("md")
        }
        BatchOutputMode::TargetDirectory => default_output_path_for(input),
    }
}

pub fn spawn_single_convert(source: String, options: ConvertOptions, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let _ = tx.send(WorkerEvent::SingleStarted {
            source: source.clone(),
        });
        let result = converter::convert(&source, &options).map_err(|e| e.to_string());
        let _ = tx.send(WorkerEvent::SingleFinished { result });
    });
}

pub fn spawn_batch_convert(
    base_dir: PathBuf,
    files: Vec<PathBuf>,
    mode: BatchOutputMode,
    target_dir: String,
    options: ConvertOptions,
    tx: Sender<WorkerEvent>,
) {
    thread::spawn(move || {
        let _ = tx.send(WorkerEvent::BatchStarted { total: files.len() });
        let mut succeeded = 0usize;
        let mut failed = 0usize;

        for (index, file) in files.iter().enumerate() {
            let source_str = file.to_string_lossy().to_string();
            let out_path = resolve_batch_output_path(file, &base_dir, mode, &target_dir);

            match converter::convert(&source_str, &options) {
                Ok(res) => {
                    if let Some(parent) = out_path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    match fs::write(&out_path, &res.markdown) {
                        Ok(()) => {
                            succeeded += 1;
                            let warn_suffix = if res.warnings.is_empty() {
                                String::new()
                            } else {
                                format!("（{} 条提示）", res.warnings.len())
                            };
                            let _ = tx.send(WorkerEvent::BatchItemDone {
                                index,
                                source: source_str,
                                output_path: Some(out_path.to_string_lossy().to_string()),
                                engine_label: res.engine.label().to_string(),
                                duration_ms: res.duration_ms,
                                success: true,
                                message: format!("{} 字符{warn_suffix}", res.output_chars),
                            });
                        }
                        Err(e) => {
                            failed += 1;
                            let _ = tx.send(WorkerEvent::BatchItemDone {
                                index,
                                source: source_str,
                                output_path: None,
                                engine_label: res.engine.label().to_string(),
                                duration_ms: res.duration_ms,
                                success: false,
                                message: format!("写入失败: {e}"),
                            });
                        }
                    }
                }
                Err(e) => {
                    failed += 1;
                    let _ = tx.send(WorkerEvent::BatchItemDone {
                        index,
                        source: source_str,
                        output_path: None,
                        engine_label: "-".to_string(),
                        duration_ms: 0,
                        success: false,
                        message: e.to_string(),
                    });
                }
            }
        }

        let _ = tx.send(WorkerEvent::BatchFinished { succeeded, failed });
    });
}

pub fn spawn_probe_external(custom_path: String, tx: Sender<WorkerEvent>) {
    thread::spawn(move || {
        let status = converter::external::probe_external_cli(&custom_path);
        let _ = tx.send(WorkerEvent::ExternalProbeDone(status));
    });
}
