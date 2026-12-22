# Third-Party Notices

PulseMark builds upon open-source Rust crates and relates to the following projects:

- **PulseUART** (`https://github.com/LiuLiu-QAQ/PulseUART`) — a collaborative project in which `NoxiousKoala1` participated, contributing part of the appearance and UI as well as most of the animations; PulseMark reuses that GPUI Kit UI/theme/motion design system, static CRT Windows build setup, and GitHub Actions release flow.
- **AGY-markitdown** (`https://github.com/NoxiousKoala1/AGY-markitdown`) — `NoxiousKoala1`'s own project whose document-to-Markdown workflow PulseMark extends into a native Rust + GPUI Kit desktop app and CLI.
- **Microsoft MarkItDown** (`https://github.com/microsoft/markitdown`) — upstream optional external CLI fallback target for OCR, audio/video transcription, `.msg`, YouTube transcripts, and scanned PDFs.

Key Rust dependencies are declared in `rust-ui/Cargo.toml` and subject to their respective licenses (`MIT`, `Apache-2.0`, `MPL-2.0`, `ISC`, etc.).
