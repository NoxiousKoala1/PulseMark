use std::io::Read;
use std::time::Duration;

use crate::converter::{BuiltinResult, ConvertError, convert_bytes_builtin};
use crate::model::ConvertOptions;

const MAX_RESPONSE_BYTES: u64 = 20 * 1024 * 1024;

pub(crate) fn fetch_and_convert(
    url: &str,
    options: &ConvertOptions,
) -> Result<(BuiltinResult, String, Option<u64>), ConvertError> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(options.external_timeout_secs.clamp(5, 120)))
        .redirects(5)
        .user_agent("PulseMark/0.1 (+https://github.com/NoxiousKoala1/PulseMark)")
        .build();

    let resp = agent
        .get(url)
        .call()
        .map_err(|e| ConvertError::Failed(format!("网络请求失败 ({url}): {e}")))?;

    let content_type = resp
        .content_type()
        .to_ascii_lowercase();
    let content_len = resp
        .header("content-length")
        .and_then(|v| v.parse::<u64>().ok());

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| ConvertError::Failed(format!("读取响应失败: {e}")))?;

    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(ConvertError::Failed(
            "网页/文件响应超过 20 MB 安全限制。".to_string(),
        ));
    }

    let ext = if content_type.contains("pdf") {
        "pdf"
    } else if content_type.contains("json") {
        "json"
    } else if content_type.contains("csv") {
        "csv"
    } else if content_type.contains("xml") || content_type.contains("rss") || content_type.contains("atom") {
        "xml"
    } else if content_type.contains("text/plain") || content_type.contains("text/markdown") {
        "txt"
    } else {
        "html"
    };

    let size = content_len.or(Some(bytes.len() as u64));
    let res = convert_bytes_builtin(&bytes, ext, url, options, 0)?;
    Ok((res, ext.to_string(), size))
}
