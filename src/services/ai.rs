use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::models::{AiProvider, ChatRole};

const MAX_DOC_CONTEXT_BYTES: usize = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpTimeouts {
    pub resolve_ms: i32,
    pub connect_ms: i32,
    pub send_ms: i32,
    pub receive_ms: i32,
}

const TIMEOUTS_PROBE: HttpTimeouts = HttpTimeouts {
    resolve_ms: 10_000,
    connect_ms: 10_000,
    send_ms: 15_000,
    receive_ms: 25_000,
};

const TIMEOUTS_CHAT: HttpTimeouts = HttpTimeouts {
    resolve_ms: 15_000,
    connect_ms: 15_000,
    send_ms: 30_000,
    receive_ms: 180_000,
};

pub fn format_winhttp_code(code: i32) -> Option<&'static str> {
    match code {
        12002 => Some(
            "Request timed out waiting for server response (WinHTTP 12002). Check your network/proxy or try a faster model.",
        ),
        12007 => Some(
            "Could not resolve server hostname (WinHTTP 12007). Check your internet connection and endpoint URL.",
        ),
        12029 => Some(
            "Could not connect to server (WinHTTP 12029). Check that the endpoint is reachable.",
        ),
        12030 => Some("Connection was closed unexpectedly by the server (WinHTTP 12030)."),
        12031 => Some("Connection was reset by the server (WinHTTP 12031)."),
        12175 => Some("TLS/SSL handshake failed (WinHTTP 12175)."),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn format_winhttp_error(context: &str, err: std::io::Error) -> anyhow::Error {
    if let Some(code) = err.raw_os_error() {
        if let Some(friendly) = format_winhttp_code(code) {
            return anyhow::anyhow!("{context}: {friendly}");
        }
        if (12000..=12199).contains(&code) {
            return anyhow::anyhow!("{context}: WinHTTP error {code}");
        }
    }
    anyhow::anyhow!("{context}: {err}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AiDocumentContext {
    pub file_name: String,
    pub latex_source: String,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AiChatRequest {
    pub provider: AiProvider,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub temperature: f32,
    pub max_tokens: Option<u32>,
    pub system_prompt: String,
    pub document_context: Option<AiDocumentContext>,
    pub history: Vec<(ChatRole, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub is_https: bool,
    pub host: String,
    pub port: u16,
    pub path_prefix: String,
}

pub fn parse_http_url(raw: &str) -> Result<ParsedUrl> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Endpoint URL cannot be empty");
    }
    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        bail!("Endpoint URL must start with https:// or http://");
    };

    let (authority, raw_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        bail!("Invalid endpoint host in '{trimmed}'");
    }

    let (host, port) = if let Some(bracket_end) = authority.starts_with('[').then(|| authority.find(']')).flatten() {
        let host_part = &authority[1..bracket_end];
        let after = &authority[bracket_end + 1..];
        let port = if let Some(p_str) = after.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .with_context(|| format!("Invalid port '{p_str}' in endpoint URL"))?
        } else if after.is_empty() {
            if is_https { 443 } else { 80 }
        } else {
            bail!("Invalid endpoint host in '{trimmed}'");
        };
        (host_part.to_string(), port)
    } else if let Some(colon) = authority.rfind(':') {
        let host_part = &authority[..colon];
        let port_str = &authority[colon + 1..];
        let port = port_str
            .parse::<u16>()
            .with_context(|| format!("Invalid port '{port_str}' in endpoint URL"))?;
        (host_part.to_string(), port)
    } else {
        (authority.to_string(), if is_https { 443 } else { 80 })
    };

    if host.is_empty() || host.chars().any(char::is_whitespace) {
        bail!("Invalid endpoint host in '{trimmed}'");
    }

    let clean_path = raw_path.split(['?', '#']).next().unwrap_or("");
    let path_prefix = clean_path.trim_end_matches('/').to_string();

    Ok(ParsedUrl {
        is_https,
        host,
        port,
        path_prefix,
    })
}

pub fn validate_model_name(provider: AiProvider, model: &str) -> Result<String> {
    let mut trimmed = model.trim();
    if provider == AiProvider::Gemini {
        trimmed = trimmed.strip_prefix("models/").unwrap_or(trimmed).trim();
    }
    if trimmed.is_empty() {
        bail!("Model name cannot be empty");
    }
    if trimmed.len() > 200
        || trimmed.contains("..")
        || trimmed.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\')
        })
    {
        bail!("Model ID '{trimmed}' contains invalid characters");
    }
    Ok(trimmed.to_string())
}

fn truncate_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn build_system_instruction(req: &AiChatRequest) -> String {
    let mut sections = vec![
        "You are Prism AI, an expert scientific writing and LaTeX assistant inside Prism. Give clear, accurate, concise guidance and valid LaTeX snippets when requested.".to_string(),
    ];

    let custom = req.system_prompt.trim();
    if !custom.is_empty() {
        sections.push(format!("User instructions:\n{custom}"));
    }

    if let Some(doc) = &req.document_context {
        let mut ctx = format!("Active LaTeX file: {}\n", doc.file_name);
        if !doc.diagnostics.is_empty() {
            ctx.push_str("Compiler diagnostics:\n");
            for d in doc.diagnostics.iter().take(20) {
                ctx.push_str("- ");
                ctx.push_str(d);
                ctx.push('\n');
            }
        }
        let clipped = truncate_utf8_prefix(&doc.latex_source, MAX_DOC_CONTEXT_BYTES);
        ctx.push_str("```latex\n");
        ctx.push_str(clipped);
        if clipped.len() < doc.latex_source.len() {
            ctx.push_str("\n% ... (truncated)");
        }
        ctx.push_str("\n```");
        sections.push(ctx);
    }

    sections.join("\n\n")
}

pub fn build_gemini_request_body(req: &AiChatRequest) -> Value {
    let contents: Vec<Value> = req
        .history
        .iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(role, text)| {
            let api_role = match role {
                ChatRole::User => "user",
                ChatRole::Assistant => "model",
            };
            json!({
                "role": api_role,
                "parts": [{ "text": text }]
            })
        })
        .collect();

    let sys_text = build_system_instruction(req);
    let mut gen_cfg = json!({
        "temperature": req.temperature.clamp(0.0, 2.0)
    });
    if let Some(max_tok) = req.max_tokens {
        gen_cfg["maxOutputTokens"] = json!(max_tok);
    }

    json!({
        "systemInstruction": {
            "parts": [{ "text": sys_text }]
        },
        "contents": contents,
        "generationConfig": gen_cfg
    })
}

fn is_openai_reasoning_model(model: &str) -> bool {
    let bare = model.rsplit('/').next().unwrap_or(model).to_ascii_lowercase();
    bare.starts_with("o1")
        || bare.starts_with("o3")
        || bare.starts_with("o4")
        || bare.starts_with("gpt-5")
}

fn anthropic_supports_temperature(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    !(lower.contains("4-7")
        || lower.contains("4.7")
        || lower.contains("-5-")
        || lower.contains("5.5")
        || lower.contains("5-5")
        || lower.contains("5-2"))
}

pub fn build_openai_request_body(req: &AiChatRequest, model: &str) -> Value {
    let sys_text = build_system_instruction(req);
    let mut messages = vec![json!({
        "role": "system",
        "content": sys_text
    })];
    for (role, text) in &req.history {
        if text.trim().is_empty() {
            continue;
        }
        let api_role = match role {
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
        };
        messages.push(json!({
            "role": api_role,
            "content": text
        }));
    }

    let mut body = json!({
        "model": model,
        "messages": messages,
    });
    if is_openai_reasoning_model(model) {
        if let Some(max_tok) = req.max_tokens {
            body["max_completion_tokens"] = json!(max_tok);
        }
    } else {
        body["temperature"] = json!(req.temperature.clamp(0.0, 2.0));
        if let Some(max_tok) = req.max_tokens {
            body["max_tokens"] = json!(max_tok);
        }
    }
    body
}

pub fn build_anthropic_request_body(req: &AiChatRequest, model: &str) -> Value {
    let sys_text = build_system_instruction(req);
    let mut normalized: Vec<(&'static str, String)> = Vec::new();
    for (role, text) in &req.history {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let api_role = match role {
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
        };
        if normalized.is_empty() && api_role != "user" {
            continue;
        }
        if let Some((last_role, last_text)) = normalized.last_mut()
            && *last_role == api_role
        {
            last_text.push_str("\n\n");
            last_text.push_str(trimmed);
            continue;
        }
        normalized.push((api_role, trimmed.to_string()));
    }

    let messages: Vec<Value> = normalized
        .into_iter()
        .map(|(role, content)| json!({ "role": role, "content": content }))
        .collect();

    let mut body = json!({
        "model": model,
        "max_tokens": req.max_tokens.unwrap_or(4096),
        "messages": messages
    });
    if !sys_text.trim().is_empty() {
        body["system"] = json!(sys_text);
    }
    if anthropic_supports_temperature(model) {
        body["temperature"] = json!(req.temperature.clamp(0.0, 1.0));
    }
    body
}

fn extract_error_detail(status: u32, body: &str, provider_label: &str) -> anyhow::Error {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let detail = parsed
        .as_ref()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/error"))
                .or_else(|| v.pointer("/message"))
                .and_then(|x| x.as_str())
        })
        .map(str::to_string)
        .unwrap_or_else(|| {
            let snippet = truncate_utf8_prefix(body.trim(), 240);
            if snippet.is_empty() {
                "empty response".to_string()
            } else {
                snippet.to_string()
            }
        });
    anyhow::anyhow!("{provider_label} API error (HTTP {status}): {detail}")
}

pub fn parse_gemini_response(status: u32, body: &str) -> Result<String> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "Gemini"));
    }

    let json: Value = serde_json::from_str(body).context("Gemini API returned invalid JSON")?;
    let mut reply_parts = Vec::new();
    let mut thought_fallback = Vec::new();
    if let Some(parts) = json
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
    {
        for part in parts {
            let is_thought = part.get("thought").and_then(|v| v.as_bool()) == Some(true);
            if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                if is_thought {
                    thought_fallback.push(t);
                } else {
                    reply_parts.push(t);
                }
            }
        }
    }

    let joined = reply_parts.join("");
    if !joined.trim().is_empty() {
        return Ok(joined.trim().to_string());
    }
    let fallback_joined = thought_fallback.join("");
    if !fallback_joined.trim().is_empty() {
        return Ok(fallback_joined.trim().to_string());
    }

    if let Some(reason) = json
        .pointer("/promptFeedback/blockReason")
        .and_then(|v| v.as_str())
    {
        bail!("Gemini blocked the prompt ({reason})");
    }

    if let Some(finish) = json
        .pointer("/candidates/0/finishReason")
        .and_then(|v| v.as_str())
    {
        bail!("Gemini returned no text output (finishReason: {finish})");
    }

    bail!("Gemini returned an empty response");
}

pub fn parse_openai_response(status: u32, body: &str) -> Result<String> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "OpenAI-compatible"));
    }

    let json: Value =
        serde_json::from_str(body).context("Endpoint returned invalid JSON")?;

    let content_val = json.pointer("/choices/0/message/content");
    if let Some(text) = content_val.and_then(|v| v.as_str()) {
        if !text.trim().is_empty() {
            return Ok(text.trim().to_string());
        }
    } else if let Some(blocks) = content_val.and_then(|v| v.as_array()) {
        let mut parts = Vec::new();
        for blk in blocks {
            if let Some(t) = blk.get("text").and_then(|v| v.as_str()) {
                parts.push(t);
            }
        }
        let joined = parts.join("");
        if !joined.trim().is_empty() {
            return Ok(joined.trim().to_string());
        }
    }

    bail!("Model returned an empty response");
}

pub fn parse_anthropic_response(status: u32, body: &str) -> Result<String> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "Anthropic"));
    }

    let json: Value =
        serde_json::from_str(body).context("Anthropic API returned invalid JSON")?;
    let mut parts = Vec::new();
    if let Some(blocks) = json.get("content").and_then(|v| v.as_array()) {
        for blk in blocks {
            if blk.get("type").and_then(|v| v.as_str()) == Some("text")
                && let Some(t) = blk.get("text").and_then(|v| v.as_str())
            {
                parts.push(t);
            }
        }
    }
    let joined = parts.join("");
    if !joined.trim().is_empty() {
        return Ok(joined.trim().to_string());
    }
    bail!("Anthropic returned an empty response");
}

fn resolve_endpoint_and_headers(
    provider: AiProvider,
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
) -> Result<(ParsedUrl, String, Vec<(String, String)>)> {
    let effective_base = if base_url.trim().is_empty() {
        provider.default_base_url()
    } else {
        base_url.trim()
    };
    let parsed = parse_http_url(effective_base)?;
    let prefix = parsed.path_prefix.clone();

    let key = api_key.map(str::trim).filter(|k| !k.is_empty());
    let is_local_host = matches!(
        parsed.host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    );
    if provider.requires_api_key() && key.is_none() && !is_local_host {
        bail!(
            "No API key configured for {}. Add one in Settings -> Models.",
            provider.label()
        );
    }

    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    let full_path = match provider {
        AiProvider::Gemini => {
            if let Some(k) = key {
                headers.push(("x-goog-api-key".to_string(), k.to_string()));
            }
            if prefix.ends_with(":generateContent") {
                prefix
            } else {
                format!("{prefix}/models/{model}:generateContent")
            }
        }
        AiProvider::OpenAiCompatible | AiProvider::Ollama => {
            if let Some(k) = key {
                headers.push(("Authorization".to_string(), format!("Bearer {k}")));
            }
            if prefix.ends_with("/chat/completions") {
                prefix
            } else {
                format!("{prefix}/chat/completions")
            }
        }
        AiProvider::Anthropic => {
            if let Some(k) = key {
                headers.push(("x-api-key".to_string(), k.to_string()));
            }
            headers.push(("anthropic-version".to_string(), "2023-06-01".to_string()));
            if prefix.ends_with("/messages") {
                prefix
            } else {
                format!("{prefix}/messages")
            }
        }
    };

    Ok((parsed, full_path, headers))
}

fn is_transient_http_status(status: u32) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

fn http_request_with_retry(
    method: &str,
    parsed: &ParsedUrl,
    path: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeouts: HttpTimeouts,
    max_retries: usize,
) -> Result<(u32, String)> {
    const BACKOFF_MS: [u64; 2] = [900, 2000];
    let limit = max_retries.min(BACKOFF_MS.len());
    let mut attempt = 0usize;
    loop {
        let (status, resp_body) = http_request(method, parsed, path, headers, body, timeouts)?;
        if !is_transient_http_status(status) || attempt >= limit {
            return Ok((status, resp_body));
        }
        std::thread::sleep(std::time::Duration::from_millis(BACKOFF_MS[attempt]));
        attempt += 1;
    }
}

fn dispatch_ai_chat_with_timeouts(req: &AiChatRequest, timeouts: HttpTimeouts) -> Result<String> {
    if req.history.is_empty() {
        bail!("Chat history is empty");
    }
    let model = validate_model_name(req.provider, &req.model)?;
    let (parsed, full_path, headers) = resolve_endpoint_and_headers(
        req.provider,
        &req.base_url,
        &model,
        req.api_key.as_deref(),
    )?;

    let payload = match req.provider {
        AiProvider::Gemini => build_gemini_request_body(req),
        AiProvider::OpenAiCompatible | AiProvider::Ollama => build_openai_request_body(req, &model),
        AiProvider::Anthropic => build_anthropic_request_body(req, &model),
    };
    let body_bytes = serde_json::to_vec(&payload)?;
    let (status, resp_body) = http_request_with_retry(
        "POST",
        &parsed,
        &full_path,
        &headers,
        Some(&body_bytes),
        timeouts,
        2,
    )?;

    match req.provider {
        AiProvider::Gemini => parse_gemini_response(status, &resp_body),
        AiProvider::OpenAiCompatible | AiProvider::Ollama => parse_openai_response(status, &resp_body),
        AiProvider::Anthropic => parse_anthropic_response(status, &resp_body),
    }
}

#[allow(dead_code)]
pub fn send_ai_chat(req: &AiChatRequest) -> Result<String> {
    dispatch_ai_chat_with_timeouts(req, TIMEOUTS_CHAT)
}

pub fn send_ai_latex_edit(req: &AiChatRequest) -> Result<String> {
    let mut edit_req = req.clone();
    let edit_guidance = concat!(
        "You are editing the active LaTeX file directly inside Prism. ",
        "Respond ONLY with a single JSON object (no markdown outside JSON):\n",
        "- For targeted changes: {\"summary\": \"1-3 concise sentences describing what changed\", \"edits\": [{\"search\": \"exact verbatim snippet from the active file\", \"replace\": \"replacement LaTeX\"}]}\n",
        "- For broad rewrites across the file: {\"summary\": \"1-3 concise sentences describing what changed\", \"updated_latex\": \"complete updated .tex file contents\"}\n",
        "- If the user only asked a question without requesting file edits: {\"summary\": \"concise direct answer\", \"no_changes\": true}\n",
        "Make sure all LaTeX compiles cleanly and keep `search` snippets exact and unambiguous."
    );
    if edit_req.system_prompt.trim().is_empty() {
        edit_req.system_prompt = edit_guidance.to_string();
    } else {
        edit_req.system_prompt = format!("{edit_guidance}\n\n{}", edit_req.system_prompt.trim());
    }
    dispatch_ai_chat_with_timeouts(&edit_req, TIMEOUTS_CHAT)
}

fn gemini_model_is_text_chat(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    !lower.contains("-tts")
        && !lower.contains("-image")
        && !lower.contains("-audio")
        && !lower.contains("embedding")
        && !lower.starts_with("imagen-")
        && !lower.starts_with("veo-")
        && !lower.contains("robotics")
        && !lower.contains("nano-banana")
        && lower != "aqa"
}

fn gemini_model_rank(id: &str) -> (u8, String) {
    let lower = id.to_ascii_lowercase();
    let tier = if lower.starts_with("gemini-") && !lower.contains("exp") && !lower.contains("preview") && !lower.contains("latest") {
        0
    } else if lower.starts_with("gemini-") && !lower.contains("exp") {
        1
    } else if lower.starts_with("gemini-") {
        2
    } else {
        3
    };
    (tier, lower)
}

pub fn parse_gemini_models_response(status: u32, body: &str) -> Result<Vec<DiscoveredModel>> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "Gemini"));
    }
    let json: Value = serde_json::from_str(body).context("Gemini models endpoint returned invalid JSON")?;
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            let supports_gen = item
                .get("supportedGenerationMethods")
                .and_then(|v| v.as_array())
                .map(|methods| {
                    methods
                        .iter()
                        .any(|m| m.as_str() == Some("generateContent"))
                })
                .unwrap_or(true);
            if !supports_gen {
                continue;
            }
            let Some(raw_name) = item.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
            if id.is_empty() || !gemini_model_is_text_chat(id) || !seen.insert(id.to_string()) {
                continue;
            }
            let display_name = item
                .get("displayName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            out.push(DiscoveredModel {
                id: id.to_string(),
                display_name,
            });
        }
    }
    out.sort_by(|a, b| {
        let (ta, la) = gemini_model_rank(&a.id);
        let (tb, lb) = gemini_model_rank(&b.id);
        ta.cmp(&tb).then_with(|| lb.cmp(&la))
    });
    Ok(out)
}

fn openai_model_is_text_chat(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    !lower.contains("embedding")
        && !lower.contains("whisper")
        && !lower.contains("tts-")
        && !lower.contains("dall-e")
        && !lower.contains("moderation")
        && !lower.starts_with("davinci-")
        && !lower.starts_with("babbage-")
}

pub fn parse_openai_models_response(status: u32, body: &str) -> Result<Vec<DiscoveredModel>> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "OpenAI-compatible"));
    }
    let json: Value = serde_json::from_str(body).context("Models endpoint returned invalid JSON")?;
    let mut entries: Vec<(i64, DiscoveredModel)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(raw_id) = item.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = raw_id.trim();
            if id.is_empty() || !openai_model_is_text_chat(id) || !seen.insert(id.to_string()) {
                continue;
            }
            let created = item.get("created").and_then(|v| v.as_i64()).unwrap_or(0);
            let display_name = item
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            entries.push((
                created,
                DiscoveredModel {
                    id: id.to_string(),
                    display_name,
                },
            ));
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    Ok(entries.into_iter().map(|(_, m)| m).collect())
}

pub fn parse_anthropic_models_response(status: u32, body: &str) -> Result<Vec<DiscoveredModel>> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "Anthropic"));
    }
    let json: Value = serde_json::from_str(body).context("Anthropic models endpoint returned invalid JSON")?;
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(raw_id) = item.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = raw_id.trim();
            if id.is_empty() || !seen.insert(id.to_string()) {
                continue;
            }
            let display_name = item
                .get("display_name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            out.push(DiscoveredModel {
                id: id.to_string(),
                display_name,
            });
        }
    }
    Ok(out)
}

pub fn parse_ollama_tags_response(status: u32, body: &str) -> Result<Vec<DiscoveredModel>> {
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, body, "Ollama"));
    }
    let json: Value = serde_json::from_str(body).context("Ollama tags endpoint returned invalid JSON")?;
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            let raw_id = item
                .get("name")
                .or_else(|| item.get("model"))
                .and_then(|v| v.as_str());
            let Some(raw_id) = raw_id else {
                continue;
            };
            let id = raw_id.trim();
            if id.is_empty() || !seen.insert(id.to_string()) {
                continue;
            }
            out.push(DiscoveredModel {
                id: id.to_string(),
                display_name: None,
            });
        }
    }
    Ok(out)
}

fn strip_endpoint_action_suffix(prefix: &str, suffixes: &[&str]) -> String {
    for suffix in suffixes {
        if let Some(stripped) = prefix.strip_suffix(suffix) {
            return stripped.trim_end_matches('/').to_string();
        }
    }
    prefix.to_string()
}

pub fn fetch_available_models(
    provider: AiProvider,
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<DiscoveredModel>> {
    let effective_base = if base_url.trim().is_empty() {
        provider.default_base_url()
    } else {
        base_url.trim()
    };
    let parsed = parse_http_url(effective_base)?;
    let key = api_key.map(str::trim).filter(|k| !k.is_empty());
    let is_local_host = matches!(
        parsed.host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    );
    if provider.requires_api_key() && key.is_none() && !is_local_host {
        bail!(
            "API key required to fetch {} models.",
            provider.label()
        );
    }

    match provider {
        AiProvider::Gemini => {
            let prefix = strip_endpoint_action_suffix(&parsed.path_prefix, &[":generateContent"]);
            let path = format!("{prefix}/models?pageSize=100");
            let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
            if let Some(k) = key {
                headers.push(("x-goog-api-key".to_string(), k.to_string()));
            }
            let (status, body) =
                http_request_with_retry("GET", &parsed, &path, &headers, None, TIMEOUTS_PROBE, 1)?;
            parse_gemini_models_response(status, &body)
        }
        AiProvider::OpenAiCompatible => {
            let prefix = strip_endpoint_action_suffix(&parsed.path_prefix, &["/chat/completions"]);
            let path = format!("{prefix}/models");
            let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
            if let Some(k) = key {
                headers.push(("Authorization".to_string(), format!("Bearer {k}")));
            }
            let (status, body) =
                http_request_with_retry("GET", &parsed, &path, &headers, None, TIMEOUTS_PROBE, 1)?;
            parse_openai_models_response(status, &body)
        }
        AiProvider::Anthropic => {
            let prefix = strip_endpoint_action_suffix(&parsed.path_prefix, &["/messages"]);
            let path = format!("{prefix}/models?limit=100");
            let mut headers = vec![
                ("Accept".to_string(), "application/json".to_string()),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ];
            if let Some(k) = key {
                headers.push(("x-api-key".to_string(), k.to_string()));
            }
            let (status, body) =
                http_request_with_retry("GET", &parsed, &path, &headers, None, TIMEOUTS_PROBE, 1)?;
            parse_anthropic_models_response(status, &body)
        }
        AiProvider::Ollama => {
            let prefix = strip_endpoint_action_suffix(&parsed.path_prefix, &["/chat/completions"]);
            let v1_path = format!("{prefix}/models");
            let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
            if let Some(k) = key {
                headers.push(("Authorization".to_string(), format!("Bearer {k}")));
            }
            if let Ok((status, body)) =
                http_request_with_retry("GET", &parsed, &v1_path, &headers, None, TIMEOUTS_PROBE, 1)
                && let Ok(models) = parse_openai_models_response(status, &body)
                && !models.is_empty()
            {
                return Ok(models);
            }
            let (status, body) = http_request_with_retry(
                "GET",
                &parsed,
                "/api/tags",
                &headers,
                None,
                TIMEOUTS_PROBE,
                1,
            )?;
            parse_ollama_tags_response(status, &body)
        }
    }
}

pub fn build_gemini_probe_body(model: &str) -> Value {
    let lower = model.trim().to_ascii_lowercase();
    let mut gen_cfg = json!({
        "temperature": 0.0
    });
    if lower.starts_with("gemini-2.5-") {
        let budget = if lower.contains("pro") { 128 } else { 0 };
        gen_cfg["thinkingConfig"] = json!({ "thinkingBudget": budget });
    } else if lower.starts_with("gemini-3") {
        gen_cfg["thinkingConfig"] = json!({ "thinkingLevel": "low" });
    }

    json!({
        "contents": [{
            "role": "user",
            "parts": [{ "text": "Reply with OK." }]
        }],
        "generationConfig": gen_cfg
    })
}

fn verify_gemini_model_metadata(
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
) -> Result<()> {
    let effective_base = if base_url.trim().is_empty() {
        AiProvider::Gemini.default_base_url()
    } else {
        base_url.trim()
    };
    let parsed = parse_http_url(effective_base)?;
    let prefix = strip_endpoint_action_suffix(&parsed.path_prefix, &[":generateContent"]);
    let path = format!("{prefix}/models/{model}");
    let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        headers.push(("x-goog-api-key".to_string(), k.to_string()));
    }
    let (status, body) =
        http_request_with_retry("GET", &parsed, &path, &headers, None, TIMEOUTS_PROBE, 1)?;
    if !(200..=299).contains(&status) {
        return Err(extract_error_detail(status, &body, "Gemini"));
    }
    Ok(())
}

pub fn test_ai_connection(
    provider: AiProvider,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
) -> Result<String> {
    let clean_model = validate_model_name(provider, model)?;
    if provider == AiProvider::Gemini {
        verify_gemini_model_metadata(base_url, api_key, &clean_model)?;
        let (parsed, full_path, headers) =
            resolve_endpoint_and_headers(provider, base_url, &clean_model, api_key)?;
        let body_bytes = serde_json::to_vec(&build_gemini_probe_body(&clean_model))?;
        let probe_res = http_request_with_retry(
            "POST",
            &parsed,
            &full_path,
            &headers,
            Some(&body_bytes),
            TIMEOUTS_PROBE,
            1,
        )
        .and_then(|(status, resp_body)| parse_gemini_response(status, &resp_body));

        return match probe_res {
            Ok(_) => Ok(format!("Connected to {clean_model} (Gemini)")),
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("HTTP 503") || msg.contains("12002") || msg.contains("timed out") {
                    Ok(format!(
                        "API key & {clean_model} verified — Google's inference endpoint is currently slow or overloaded. Retry shortly or try a Flash / Flash-Lite model."
                    ))
                } else {
                    Err(err)
                }
            }
        };
    }

    let max_tokens = match provider {
        AiProvider::Anthropic => Some(64),
        // Do not cap output tokens on test probes for OpenAI reasoning models,
        // where thinking tokens share the completion budget.
        _ => None,
    };
    let req = AiChatRequest {
        provider,
        base_url: base_url.to_string(),
        api_key: api_key.map(str::to_string),
        model: clean_model.clone(),
        temperature: 0.2,
        max_tokens,
        system_prompt: String::new(),
        document_context: None,
        history: vec![(ChatRole::User, "Reply with OK.".to_string())],
    };
    let (parsed, full_path, headers) =
        resolve_endpoint_and_headers(provider, base_url, &clean_model, api_key)?;
    let payload = match provider {
        AiProvider::OpenAiCompatible | AiProvider::Ollama => {
            build_openai_request_body(&req, &clean_model)
        }
        AiProvider::Anthropic => build_anthropic_request_body(&req, &clean_model),
        AiProvider::Gemini => unreachable!(),
    };
    let body_bytes = serde_json::to_vec(&payload)?;
    let (status, resp_body) = http_request_with_retry(
        "POST",
        &parsed,
        &full_path,
        &headers,
        Some(&body_bytes),
        TIMEOUTS_PROBE,
        1,
    )?;
    match provider {
        AiProvider::OpenAiCompatible | AiProvider::Ollama => {
            parse_openai_response(status, &resp_body)?
        }
        AiProvider::Anthropic => parse_anthropic_response(status, &resp_body)?,
        AiProvider::Gemini => unreachable!(),
    };
    Ok(format!("Connected to {clean_model} ({})", provider.label()))
}

#[cfg(target_os = "windows")]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(target_os = "windows")]
fn http_request(
    method: &str,
    parsed: &ParsedUrl,
    path: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeouts: HttpTimeouts,
) -> Result<(u32, String)> {
    use std::ffi::c_void;
    use std::ptr;

    type HInternet = *mut c_void;

    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_ACCESS_TYPE_NO_PROXY: u32 = 1;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            psz_agent_w: *const u16,
            dw_access_type: u32,
            psz_proxy_w: *const u16,
            psz_proxy_bypass_w: *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            h_internet: HInternet,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpConnect(
            h_session: HInternet,
            pswz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            h_connect: HInternet,
            pwsz_verb: *const u16,
            pwsz_object_name: *const u16,
            pwsz_version: *const u16,
            pwsz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSendRequest(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *mut c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: HInternet, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            h_request: HInternet,
            dw_info_level: u32,
            pwsz_name: *const u16,
            lp_buffer: *mut c_void,
            lpdw_buffer_length: *mut u32,
            lpdw_index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(h_request: HInternet, lpdw_number_of_bytes_available: *mut u32) -> i32;
        fn WinHttpReadData(
            h_request: HInternet,
            lp_buffer: *mut c_void,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: HInternet) -> i32;
    }

    struct WinHttpHandle(HInternet);
    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let agent_w = to_wide_null("PrismLocal/1.0");
    // Prefer system default proxy over WPAD auto-proxy, which can hang on Windows networks.
    let mut session_raw = unsafe {
        WinHttpOpen(
            agent_w.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    };
    if session_raw.is_null() {
        session_raw = unsafe {
            WinHttpOpen(
                agent_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
    }
    if session_raw.is_null() {
        return Err(format_winhttp_error(
            "WinHTTP session initialization failed",
            std::io::Error::last_os_error(),
        ));
    }
    let session = WinHttpHandle(session_raw);

    unsafe {
        WinHttpSetTimeouts(
            session.0,
            timeouts.resolve_ms,
            timeouts.connect_ms,
            timeouts.send_ms,
            timeouts.receive_ms,
        );
    }

    let host_w = to_wide_null(&parsed.host);
    let conn_raw = unsafe { WinHttpConnect(session.0, host_w.as_ptr(), parsed.port, 0) };
    if conn_raw.is_null() {
        return Err(format_winhttp_error(
            &format!("Connection to {} failed", parsed.host),
            std::io::Error::last_os_error(),
        ));
    }
    let conn = WinHttpHandle(conn_raw);

    let verb_w = to_wide_null(method);
    let path_str = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let path_w = to_wide_null(&path_str);
    let flags = if parsed.is_https { WINHTTP_FLAG_SECURE } else { 0 };
    let req_raw = unsafe {
        WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            flags,
        )
    };
    if req_raw.is_null() {
        return Err(format_winhttp_error(
            &format!("Failed to open request to {}", parsed.host),
            std::io::Error::last_os_error(),
        ));
    }
    let request = WinHttpHandle(req_raw);

    unsafe {
        WinHttpSetTimeouts(
            request.0,
            timeouts.resolve_ms,
            timeouts.connect_ms,
            timeouts.send_ms,
            timeouts.receive_ms,
        );
    }

    let mut headers_str = String::new();
    for (k, v) in headers {
        headers_str.push_str(k);
        headers_str.push_str(": ");
        headers_str.push_str(v);
        headers_str.push_str("\r\n");
    }
    let headers_w = to_wide_null(&headers_str);
    let headers_len = u32::try_from(headers_w.len().saturating_sub(1))
        .context("request headers exceed WinHTTP length limit")?;
    let body_slice = body.unwrap_or(&[]);
    let body_len = u32::try_from(body_slice.len()).context("request body too large")?;

    let sent = unsafe {
        WinHttpSendRequest(
            request.0,
            headers_w.as_ptr(),
            headers_len,
            if body_slice.is_empty() {
                ptr::null_mut()
            } else {
                body_slice.as_ptr() as *mut c_void
            },
            body_len,
            body_len,
            0,
        )
    };
    if sent == 0 {
        return Err(format_winhttp_error(
            "Network request failed",
            std::io::Error::last_os_error(),
        ));
    }

    let recv = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) };
    if recv == 0 {
        return Err(format_winhttp_error(
            "Failed receiving response",
            std::io::Error::last_os_error(),
        ));
    }

    let mut status_code: u32 = 0;
    let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
    let hdr_ok = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&mut status_code as *mut u32).cast::<c_void>(),
            &mut status_size,
            ptr::null_mut(),
        )
    };
    if hdr_ok == 0 {
        return Err(format_winhttp_error(
            "Failed reading HTTP status code",
            std::io::Error::last_os_error(),
        ));
    }

    let mut response_bytes = Vec::new();
    loop {
        let mut avail: u32 = 0;
        let avail_ok = unsafe { WinHttpQueryDataAvailable(request.0, &mut avail) };
        if avail_ok == 0 {
            return Err(format_winhttp_error(
                "Failed checking response stream",
                std::io::Error::last_os_error(),
            ));
        }
        if avail == 0 {
            break;
        }
        let mut chunk = vec![0u8; avail as usize];
        let mut read: u32 = 0;
        let read_ok = unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                avail,
                &mut read,
            )
        };
        if read_ok == 0 {
            return Err(format_winhttp_error(
                "Failed reading response stream",
                std::io::Error::last_os_error(),
            ));
        }
        if read == 0 {
            break;
        }
        response_bytes.extend_from_slice(&chunk[..read as usize]);
    }

    Ok((
        status_code,
        String::from_utf8_lossy(&response_bytes).into_owned(),
    ))
}

#[cfg(not(target_os = "windows"))]
fn http_request(
    _method: &str,
    _parsed: &ParsedUrl,
    _path: &str,
    _headers: &[(String, String)],
    _body: Option<&[u8]>,
    _timeouts: HttpTimeouts,
) -> Result<(u32, String)> {
    bail!("Built-in WinHTTP AI client is currently supported on Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_http_url_supports_https_http_ports_and_paths() {
        let g = parse_http_url("https://generativelanguage.googleapis.com/v1beta/").unwrap();
        assert!(g.is_https);
        assert_eq!(g.host, "generativelanguage.googleapis.com");
        assert_eq!(g.port, 443);
        assert_eq!(g.path_prefix, "/v1beta");

        let o = parse_http_url("http://localhost:11434/v1").unwrap();
        assert!(!o.is_https);
        assert_eq!(o.host, "localhost");
        assert_eq!(o.port, 11434);
        assert_eq!(o.path_prefix, "/v1");

        assert!(parse_http_url("ftp://example.com").is_err());
        assert!(parse_http_url("").is_err());
    }

    #[test]
    fn validate_model_name_supports_universal_models_and_rejects_bad_chars() {
        assert_eq!(
            validate_model_name(AiProvider::Gemini, "models/gemini-2.5-pro ").unwrap(),
            "gemini-2.5-pro"
        );
        assert_eq!(
            validate_model_name(
                AiProvider::OpenAiCompatible,
                "anthropic/claude-3.7-sonnet:thinking"
            )
            .unwrap(),
            "anthropic/claude-3.7-sonnet:thinking"
        );
        assert_eq!(
            validate_model_name(AiProvider::Ollama, "qwen2.5-coder:32b").unwrap(),
            "qwen2.5-coder:32b"
        );
        assert!(validate_model_name(AiProvider::OpenAiCompatible, "").is_err());
        assert!(validate_model_name(AiProvider::Gemini, "gemini?key=abc").is_err());
        assert!(validate_model_name(AiProvider::OpenAiCompatible, "../evil").is_err());
    }

    #[test]
    fn build_gemini_request_body_maps_roles_and_context() {
        let req = AiChatRequest {
            provider: AiProvider::Gemini,
            base_url: AiProvider::Gemini.default_base_url().to_string(),
            api_key: Some("secret".to_string()),
            model: "gemini-2.5-flash".to_string(),
            temperature: 0.4,
            max_tokens: Some(2048),
            system_prompt: "Keep proofs rigorous.".to_string(),
            document_context: Some(AiDocumentContext {
                file_name: "main.tex".to_string(),
                latex_source: "\\section{Intro}\nHello $x^2$.".to_string(),
                diagnostics: vec!["main.tex:12 — Overfull \\hbox".to_string()],
            }),
            history: vec![
                (ChatRole::User, "Check my intro".to_string()),
                (ChatRole::Assistant, "Looks clear.".to_string()),
                (ChatRole::User, "Improve flow".to_string()),
            ],
        };

        let body = build_gemini_request_body(&req);
        let sys_text = body["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap();
        assert!(sys_text.contains("Keep proofs rigorous."));
        assert!(sys_text.contains("Active LaTeX file: main.tex"));
        assert!(sys_text.contains("Overfull \\hbox"));

        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[0]["role"], "user");
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[2]["role"], "user");
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 2048);
    }

    #[test]
    fn build_and_parse_openai_and_anthropic_payloads() {
        let req = AiChatRequest {
            provider: AiProvider::OpenAiCompatible,
            base_url: "https://openrouter.ai/api/v1".to_string(),
            api_key: Some("sk-or-test".to_string()),
            model: "deepseek/deepseek-chat".to_string(),
            temperature: 0.3,
            max_tokens: Some(1024),
            system_prompt: "".to_string(),
            document_context: None,
            history: vec![(ChatRole::User, "Hi".to_string())],
        };
        let oa = build_openai_request_body(&req, "deepseek/deepseek-chat");
        assert_eq!(oa["model"], "deepseek/deepseek-chat");
        assert_eq!(oa["messages"][0]["role"], "system");
        assert_eq!(oa["messages"][1]["role"], "user");
        assert_eq!(oa["max_tokens"], 1024);

        let oa_resp = r#"{"choices":[{"message":{"content":"Hello from GPT/OpenRouter!"}}]}"#;
        assert_eq!(
            parse_openai_response(200, oa_resp).unwrap(),
            "Hello from GPT/OpenRouter!"
        );

        let ant = build_anthropic_request_body(&req, "claude-sonnet-4-20250514");
        assert_eq!(ant["model"], "claude-sonnet-4-20250514");
        assert_eq!(ant["max_tokens"], 1024);
        assert_eq!(ant["messages"][0]["role"], "user");

        let ant_resp = r#"{"content":[{"type":"text","text":"Hello from Claude!"}]}"#;
        assert_eq!(
            parse_anthropic_response(200, ant_resp).unwrap(),
            "Hello from Claude!"
        );
    }

    #[test]
    fn parse_gemini_response_extracts_text_parts() {
        let json = r#"{
            "candidates": [{
                "content": {
                    "parts": [
                        { "text": "Here is a cleaner equation:\n" },
                        { "text": "$$E = mc^2$$" }
                    ]
                },
                "finishReason": "STOP"
            }]
        }"#;
        let out = parse_gemini_response(200, json).unwrap();
        assert_eq!(out, "Here is a cleaner equation:\n$$E = mc^2$$");
    }

    #[test]
    fn parse_gemini_response_handles_api_error_and_blocked_prompt() {
        let err_json = r#"{
            "error": {
                "code": 400,
                "message": "API key not valid. Please pass a valid API key."
            }
        }"#;
        let err = parse_gemini_response(400, err_json).unwrap_err();
        assert!(err.to_string().contains("HTTP 400"));
        assert!(err.to_string().contains("API key not valid"));

        let blocked_json = r#"{
            "promptFeedback": { "blockReason": "SAFETY" }
        }"#;
        let err2 = parse_gemini_response(200, blocked_json).unwrap_err();
        assert!(err2.to_string().contains("SAFETY"));
    }

    #[test]
    fn live_model_parsers_extract_latest_models_for_all_providers() {
        let gem_json = r#"{
            "models": [
                {
                    "name": "models/embedding-001",
                    "supportedGenerationMethods": ["embedContent"]
                },
                {
                    "name": "models/gemini-2.0-flash",
                    "displayName": "Gemini 2.0 Flash",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-2.5-pro",
                    "displayName": "Gemini 2.5 Pro",
                    "supportedGenerationMethods": ["generateContent", "countTokens"]
                }
            ]
        }"#;
        let gem = parse_gemini_models_response(200, gem_json).unwrap();
        assert_eq!(gem.len(), 2);
        assert_eq!(gem[0].id, "gemini-2.5-pro");
        assert_eq!(gem[1].id, "gemini-2.0-flash");

        let oa_json = r#"{
            "data": [
                { "id": "gpt-4o", "created": 1715000000 },
                { "id": "gpt-4.1", "created": 1744000000 },
                { "id": "gpt-4o", "created": 1715000000 }
            ]
        }"#;
        let oa = parse_openai_models_response(200, oa_json).unwrap();
        assert_eq!(oa.len(), 2);
        assert_eq!(oa[0].id, "gpt-4.1");
        assert_eq!(oa[1].id, "gpt-4o");

        let ant_json = r#"{
            "data": [
                { "id": "claude-sonnet-4-20250514", "display_name": "Claude Sonnet 4" },
                { "id": "claude-3-7-sonnet-20250219", "display_name": "Claude 3.7 Sonnet" }
            ]
        }"#;
        let ant = parse_anthropic_models_response(200, ant_json).unwrap();
        assert_eq!(ant.len(), 2);
        assert_eq!(ant[0].id, "claude-sonnet-4-20250514");

        let ol_json = r#"{
            "models": [
                { "name": "qwen2.5-coder:32b" },
                { "name": "llama3.2:latest" }
            ]
        }"#;
        let ol = parse_ollama_tags_response(200, ol_json).unwrap();
        assert_eq!(ol.len(), 2);
        assert_eq!(ol[0].id, "qwen2.5-coder:32b");
    }

    #[test]
    fn gemini_thought_parts_and_model_filtering_work_properly() {
        let thinking_json = r#"{
            "candidates": [{
                "content": {
                    "parts": [
                        { "text": "Let me think internally...", "thought": true },
                        { "text": "Final answer: OK." }
                    ]
                }
            }]
        }"#;
        assert_eq!(
            parse_gemini_response(200, thinking_json).unwrap(),
            "Final answer: OK."
        );

        let gem_json = r#"{
            "models": [
                { "name": "models/gemini-2.5-flash-preview-tts", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/imagen-3.0-generate-002", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemma-3-27b-it", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent"] }
            ]
        }"#;
        let gem = parse_gemini_models_response(200, gem_json).unwrap();
        assert_eq!(gem.len(), 2);
        assert_eq!(gem[0].id, "gemini-2.5-flash");
        assert_eq!(gem[1].id, "gemma-3-27b-it");
    }

    #[test]
    fn openai_reasoning_and_anthropic_normalization_follow_docs() {
        let req = AiChatRequest {
            provider: AiProvider::OpenAiCompatible,
            base_url: AiProvider::OpenAiCompatible.default_base_url().to_string(),
            api_key: Some("sk-test".to_string()),
            model: "o3-mini".to_string(),
            temperature: 0.4,
            max_tokens: Some(2048),
            system_prompt: String::new(),
            document_context: None,
            history: vec![
                (ChatRole::Assistant, "Orphan greeting".to_string()),
                (ChatRole::User, "Part 1".to_string()),
                (ChatRole::User, "Part 2".to_string()),
            ],
        };
        let o3 = build_openai_request_body(&req, "o3-mini");
        assert!(o3.get("temperature").is_none());
        assert!(o3.get("max_tokens").is_none());
        assert_eq!(o3["max_completion_tokens"], 2048);

        let ant = build_anthropic_request_body(&req, "claude-sonnet-5-5");
        assert!(ant.get("temperature").is_none());
        let msgs = ant["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "Part 1\n\nPart 2");

        let oa_models = r#"{
            "data": [
                { "id": "whisper-1", "created": 100 },
                { "id": "dall-e-3", "created": 200 },
                { "id": "text-embedding-3-large", "created": 300 },
                { "id": "gpt-4.1", "created": 400 }
            ]
        }"#;
        let parsed = parse_openai_models_response(200, oa_models).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "gpt-4.1");
    }

    #[test]
    fn winhttp_error_codes_and_gemini_probe_thinking_config() {
        assert!(
            format_winhttp_code(12002)
                .unwrap()
                .contains("timed out")
        );
        assert!(
            format_winhttp_code(12007)
                .unwrap()
                .contains("hostname")
        );
        assert!(
            format_winhttp_code(12029)
                .unwrap()
                .contains("connect")
        );
        assert!(
            format_winhttp_code(12175)
                .unwrap()
                .contains("TLS/SSL")
        );
        assert!(format_winhttp_code(99999).is_none());

        let flash_probe = build_gemini_probe_body("gemini-2.5-flash");
        assert_eq!(flash_probe["generationConfig"]["thinkingConfig"]["thinkingBudget"], 0);
        assert!(flash_probe["generationConfig"].get("maxOutputTokens").is_none());

        let pro_probe = build_gemini_probe_body("gemini-2.5-pro");
        assert_eq!(pro_probe["generationConfig"]["thinkingConfig"]["thinkingBudget"], 128);

        let g3_probe = build_gemini_probe_body("gemini-3-flash-preview");
        assert_eq!(
            g3_probe["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "low"
        );

        let g2_probe = build_gemini_probe_body("gemini-2.0-flash");
        assert!(g2_probe["generationConfig"].get("thinkingConfig").is_none());
    }
}
