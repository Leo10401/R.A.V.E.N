use crate::{KeyVault, ModelProvider, ModelRequest, ModelResponse, ProviderKind};
use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// Unified OpenAI-compatible adapter covering OpenAI, Groq (free LPU), OpenRouter (:free & paid), and local Ollama.
pub struct OpenAiCompatibleProvider {
    id: String,
    kind: ProviderKind,
    base_url: String,
    requires_key: bool,
    vault: Arc<KeyVault>,
    http: Client,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        id: impl Into<String>,
        kind: ProviderKind,
        base_url: impl Into<String>,
        requires_key: bool,
        vault: Arc<KeyVault>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            base_url: base_url.into(),
            requires_key,
            vault,
            http: Client::new(),
        }
    }
}

#[async_trait]
impl ModelProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> ProviderKind {
        self.kind
    }

    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse> {
        let mut user_content: Vec<Value> = vec![json!({
            "type": "text",
            "text": req.user_prompt
        })];

        for img in &req.images {
            user_content.push(json!({
                "type": "image_url",
                "image_url": {
                    "url": format!("data:{};base64,{}", img.mime_type, img.base64_data)
                }
            }));
        }

        let body = json!({
            "model": req.model,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "messages": [
                { "role": "system", "content": req.system_prompt },
                { "role": "user", "content": user_content }
            ]
        });

        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let mut builder = self.http.post(&url).json(&body);

        if self.requires_key {
            let api_key = self.vault.next_key(&self.id)?;
            builder = builder.bearer_auth(api_key);
        }
        if self.kind == ProviderKind::OpenRouter {
            builder = builder
                .header("HTTP-Referer", "https://github.com/raven-agent/local")
                .header("X-Title", "R.A.V.E.N Rust Agent");
        }

        let resp = builder
            .send()
            .await
            .with_context(|| format!("HTTP error calling {}", self.id))?;
        let status = resp.status();
        let json_val: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("{} returned {}: {}", self.id, status, json_val));
        }

        let text = json_val["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        Ok(ModelResponse {
            text,
            provider_id: self.id.clone(),
            model: req.model.clone(),
        })
    }
}

/// Anthropic Claude Messages API adapter (supports vision screenshots & computer-use prompts).
pub struct AnthropicProvider {
    vault: Arc<KeyVault>,
    http: Client,
}

impl AnthropicProvider {
    pub fn new(vault: Arc<KeyVault>) -> Self {
        Self {
            vault,
            http: Client::new(),
        }
    }
}

#[async_trait]
impl ModelProvider for AnthropicProvider {
    fn id(&self) -> &str {
        "anthropic"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse> {
        let api_key = self.vault.next_key("anthropic")?;
        let mut content: Vec<Value> = Vec::new();
        for img in &req.images {
            content.push(json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": img.mime_type,
                    "data": img.base64_data
                }
            }));
        }
        content.push(json!({ "type": "text", "text": req.user_prompt }));

        let body = json!({
            "model": req.model,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "system": req.system_prompt,
            "messages": [{ "role": "user", "content": content }]
        });

        let resp = self
            .http
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await?;

        let status = resp.status();
        let json_val: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("Anthropic returned {}: {}", status, json_val));
        }

        let text = json_val["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        Ok(ModelResponse {
            text,
            provider_id: "anthropic".into(),
            model: req.model.clone(),
        })
    }
}

/// Google Gemini REST & Live-capable multimodal adapter (Free AI Studio tier + Pro).
pub struct GeminiProvider {
    vault: Arc<KeyVault>,
    http: Client,
}

impl GeminiProvider {
    pub fn new(vault: Arc<KeyVault>) -> Self {
        Self {
            vault,
            http: Client::new(),
        }
    }

    /// Sends raw 16 kHz WAV audio directly to a normal Gemini LLM key (no separate STT key needed!).
    pub async fn complete_with_audio(
        &self,
        system_prompt: &str,
        wav_bytes: &[u8],
        model: &str,
    ) -> Result<ModelResponse> {
        use base64::Engine;
        let api_key = self.vault.next_key("gemini")?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(wav_bytes);
        let body = json!({
            "system_instruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{
                "role": "user",
                "parts": [
                    { "inline_data": { "mime_type": "audio/wav", "data": b64 } },
                    { "text": "Listen to the user's spoken request in this audio and respond with the requested JSON." }
                ]
            }],
            "generationConfig": {
                "maxOutputTokens": 1024,
                "temperature": 0.2
            }
        });

        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            model
        );
        let resp = self
            .http
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        let json_val: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("Gemini audio returned {}: {}", status, json_val));
        }
        let text = json_val["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        Ok(ModelResponse {
            text,
            provider_id: "gemini".into(),
            model: model.to_string(),
        })
    }
}

/// Transcribes a 16 kHz WAV clip using Gemini (`gemini` or `gemini_live` key) — handles quiet
/// laptop mics and any accent far more accurately than offline Windows Speech Recognition.
pub async fn transcribe_with_gemini(vault: &KeyVault, wav_bytes: &[u8]) -> Result<String> {
    use base64::Engine;
    let api_key = vault
        .next_key("gemini")
        .or_else(|_| vault.next_key("gemini_live"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(wav_bytes);
    let body = json!({
        "contents": [{
            "role": "user",
            "parts": [
                { "inline_data": { "mime_type": "audio/wav", "data": b64 } },
                { "text": "Transcribe the user's spoken words verbatim. Reply with ONLY the plain transcript text (no quotes, no markdown). If silent or unintelligible, reply empty." }
            ]
        }],
        "generationConfig": {
            "maxOutputTokens": 256,
            "temperature": 0.0
        }
    });

    let client = Client::new();
    let url = "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent";
    let resp = client
        .post(url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    let json_val: Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Gemini STT returned {}: {}", status, json_val));
    }
    Ok(json_val["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string())
}

/// Transcribes a 16 kHz WAV clip using Groq's ultra-fast Whisper API (`groq_live` or `groq` key).
pub async fn transcribe_with_groq(
    vault: &KeyVault,
    wav_bytes: Vec<u8>,
    model: &str,
) -> Result<String> {
    let api_key = vault
        .next_key("groq_live")
        .or_else(|_| vault.next_key("groq"))?;
    let part = reqwest::multipart::Part::bytes(wav_bytes)
        .file_name("speech.wav")
        .mime_str("audio/wav")?;
    let form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", model.to_string());

    let client = Client::new();
    let resp = client
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await?;
    let status = resp.status();
    let json_val: Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Groq Whisper returned {}: {}", status, json_val));
    }
    Ok(json_val["text"].as_str().unwrap_or_default().trim().to_string())
}

#[async_trait]
impl ModelProvider for GeminiProvider {
    fn id(&self) -> &str {
        "gemini"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    fn supports_native_audio(&self) -> bool {
        true
    }

    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse> {
        let api_key = self.vault.next_key("gemini")?;
        let mut parts: Vec<Value> = vec![json!({ "text": req.user_prompt })];
        for img in &req.images {
            parts.push(json!({
                "inline_data": {
                    "mime_type": img.mime_type,
                    "data": img.base64_data
                }
            }));
        }

        let body = json!({
            "system_instruction": { "parts": [{ "text": req.system_prompt }] },
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": {
                "maxOutputTokens": req.max_tokens,
                "temperature": req.temperature
            }
        });

        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            req.model
        );

        let resp = self
            .http
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        let json_val: Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("Gemini returned {}: {}", status, json_val));
        }

        let text = json_val["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        Ok(ModelResponse {
            text,
            provider_id: "gemini".into(),
            model: req.model.clone(),
        })
    }
}

/// Registry holding all built-in BYOK providers ready for role-based routing.
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn ModelProvider>>,
}

impl ProviderRegistry {
    pub fn with_defaults(vault: Arc<KeyVault>) -> Self {
        Self::with_config(vault, "http://127.0.0.1:11434/v1")
    }

    pub fn with_config(vault: Arc<KeyVault>, ollama_url: impl Into<String>) -> Self {
        let mut providers: HashMap<String, Arc<dyn ModelProvider>> = HashMap::new();
        providers.insert(
            "openai".into(),
            Arc::new(OpenAiCompatibleProvider::new(
                "openai",
                ProviderKind::OpenAi,
                "https://api.openai.com/v1",
                true,
                vault.clone(),
            )),
        );
        providers.insert(
            "groq".into(),
            Arc::new(OpenAiCompatibleProvider::new(
                "groq",
                ProviderKind::Groq,
                "https://api.groq.com/openai/v1",
                true,
                vault.clone(),
            )),
        );
        providers.insert(
            "openrouter".into(),
            Arc::new(OpenAiCompatibleProvider::new(
                "openrouter",
                ProviderKind::OpenRouter,
                "https://openrouter.ai/api/v1",
                true,
                vault.clone(),
            )),
        );
        providers.insert(
            "ollama".into(),
            Arc::new(OpenAiCompatibleProvider::new(
                "ollama",
                ProviderKind::OllamaLocal,
                ollama_url,
                false,
                vault.clone(),
            )),
        );
        providers.insert("anthropic".into(), Arc::new(AnthropicProvider::new(vault.clone())));
        providers.insert("gemini".into(), Arc::new(GeminiProvider::new(vault)));
        providers.insert("antigravity".into(), Arc::new(AntigravityCliProvider::new()));
        providers.insert("opencode".into(), Arc::new(OpenCodeCliProvider::new()));
        Self { providers }
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn ModelProvider>> {
        self.providers.get(id).cloned()
    }

    pub fn list_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.providers.keys().cloned().collect();
        ids.sort();
        ids
    }
}

/// Resolves a CLI binary on PATH and standard Windows user install locations (`%APPDATA%\npm`,
/// `%LOCALAPPDATA%\Programs`, `%USERPROFILE%\.local\bin`). Prefers `.exe` over `.cmd`/`.bat`.
pub fn resolve_cli_binary(bin: &str) -> Option<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(path_var) = std::env::var("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs.push(std::path::PathBuf::from(appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let local_p = std::path::PathBuf::from(local);
            dirs.push(local_p.join("Programs").join("antigravity"));
            dirs.push(local_p.join("antigravity").join("bin"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let prof_p = std::path::PathBuf::from(profile);
            dirs.push(prof_p.join(".local").join("bin"));
            dirs.push(prof_p.join(".antigravity").join("bin"));
        }
    }

    #[cfg(target_os = "windows")]
    let exts = [".exe", ".cmd", ".bat", ""];
    #[cfg(not(target_os = "windows"))]
    let exts = [""];

    for ext in exts {
        let candidate_name = format!("{bin}{ext}");
        for dir in &dirs {
            let full = dir.join(&candidate_name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn spawn_cli_command(bin_path: &std::path::Path, args: &[&str]) -> tokio::process::Command {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let is_batch = bin_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
            .unwrap_or(false);
        if is_batch {
            let mut cmd = tokio::process::Command::new("cmd");
            cmd.arg("/C").arg(bin_path).args(args);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd
        } else {
            let mut cmd = tokio::process::Command::new(bin_path);
            cmd.args(args);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = tokio::process::Command::new(bin_path);
        cmd.args(args);
        cmd
    }
}

/// Parses OpenCode's `--format json` NDJSON stream into concatenated assistant text,
/// surfacing structured error events instead of leaking raw `{"type":"step_start",...}` JSON.
pub fn parse_opencode_ndjson(stdout: &str) -> Result<String> {
    let mut parts = Vec::new();
    let mut saw_ndjson = false;
    let mut error_msg: Option<String> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            saw_ndjson = true;
            let ty = val["type"].as_str().unwrap_or_default();
            if ty == "error" {
                let msg = val["error"]["data"]["message"]
                    .as_str()
                    .or_else(|| val["error"]["message"].as_str())
                    .or_else(|| val["message"].as_str())
                    .unwrap_or("OpenCode returned an error event");
                error_msg = Some(msg.to_string());
            } else if ty == "text" || val["part"]["type"].as_str() == Some("text") {
                if let Some(t) = val["part"]["text"]
                    .as_str()
                    .or_else(|| val["text"].as_str())
                {
                    parts.push(t.to_string());
                }
            }
        }
    }

    if !parts.is_empty() {
        return Ok(parts.join(""));
    }
    if let Some(err) = error_msg {
        return Err(anyhow!("OpenCode error: {err}"));
    }
    if saw_ndjson {
        return Err(anyhow!(
            "OpenCode finished with 0 text tokens (model may have returned only tool/reasoning steps). Try another model like opencode/muse-ember-1.1-free."
        ));
    }
    Ok(stdout.trim().to_string())
}

/// Normalizes legacy Antigravity model aliases (e.g. `"Gemini 4 Hydrogen"`) to exact `agy --model` names.
fn normalize_antigravity_model(model: &str) -> &str {
    match model.trim() {
        "Gemini 4 Hydrogen" | "flash" | "hydrogen" => "Gemini Hydrogen (Medium)",
        "Gemini 4 Carbon" | "carbon" => "Gemini Carbon (Medium)",
        "Gemini 4 Neon" | "pro" | "neon" => "Gemini Neon (Medium)",
        "Gemini 4 Helium" | "helium" => "Gemini Helium (Medium)",
        "Orchestrator" => "Orchestrator (Neon)",
        other => other,
    }
}

/// Parses Antigravity CLI (`agy --output-format json`) output into assistant text,
/// returning `Err` whenever `status == "ERROR"` or `"error"` is non-empty.
pub fn parse_antigravity_json(stdout: &str) -> Result<String> {
    let trimmed = stdout.trim();
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        if val["status"].as_str() == Some("ERROR")
            || val["finished_reason"].as_str() == Some("error")
        {
            let err_msg = val["error"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Antigravity CLI returned ERROR status");
            return Err(anyhow!("Antigravity CLI error: {err_msg}"));
        }
        if let Some(err_msg) = val["error"].as_str().filter(|s| !s.trim().is_empty()) {
            return Err(anyhow!("Antigravity CLI error: {err_msg}"));
        }
        for key in ["response", "text", "result", "content", "output"] {
            if let Some(s) = val[key].as_str() {
                if !s.trim().is_empty() {
                    return Ok(s.to_string());
                }
            }
        }
    }
    // Fallback for NDJSON event streams if agy emits line-delimited JSON
    let mut chunks = Vec::new();
    for line in trimmed.lines() {
        if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
            if val["status"].as_str() == Some("ERROR") {
                if let Some(e) = val["error"].as_str() {
                    return Err(anyhow!("Antigravity CLI error: {e}"));
                }
            }
            if let Some(s) = val["response"]
                .as_str()
                .or_else(|| val["text"].as_str())
                .or_else(|| val["delta"].as_str())
                .or_else(|| val["content"].as_str())
            {
                if !s.is_empty() {
                    chunks.push(s.to_string());
                }
            }
        }
    }
    if !chunks.is_empty() {
        return Ok(chunks.join(""));
    }
    Ok(trimmed.to_string())
}

/// Google Antigravity CLI (`agy`) provider — uses your signed-in Antigravity plan & models
/// (Gemini 4 Hydrogen, Carbon, Neon, Orchestrator) with zero separate API key.
pub struct AntigravityCliProvider;

impl AntigravityCliProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AntigravityCliProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ModelProvider for AntigravityCliProvider {
    fn id(&self) -> &str {
        "antigravity"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::AntigravityCli
    }

    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse> {
        let bin = resolve_cli_binary("agy").ok_or_else(|| {
            anyhow!(
                "Antigravity CLI (`agy`) not found. Install in PowerShell: irm https://antigravity.google/cli/install.ps1 | iex"
            )
        })?;

        let combined_prompt = format!(
            "{}\n\nUser request:\n{}",
            req.system_prompt.trim(),
            req.user_prompt.trim()
        );

        let mut args: Vec<&str> = vec!["--output-format", "json"];
        let model_trimmed = normalize_antigravity_model(&req.model);
        if !model_trimmed.is_empty() {
            args.push("--model");
            args.push(model_trimmed);
        }
        args.push("-p");
        args.push(&combined_prompt);

        let mut cmd = spawn_cli_command(&bin, &args);
        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        let output = tokio::time::timeout(std::time::Duration::from_secs(90), cmd.output())
            .await
            .map_err(|_| anyhow!("Antigravity CLI (`agy`) timed out after 90s"))??;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if !output.status.success() && stdout.trim().is_empty() {
            return Err(anyhow!(
                "Antigravity CLI exited {}: {}",
                output.status,
                stderr.trim()
            ));
        }

        let text = parse_antigravity_json(&stdout)?;
        Ok(ModelResponse {
            text,
            provider_id: "antigravity".into(),
            model: model_trimmed.to_string(),
        })
    }
}

/// OpenCode CLI (`opencode run`) provider — uses your configured OpenCode models (including free
/// models like `opencode/deepseek-v4.1-flash-free`) via safe piped stdin & `--format json`.
pub struct OpenCodeCliProvider;

impl OpenCodeCliProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for OpenCodeCliProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ModelProvider for OpenCodeCliProvider {
    fn id(&self) -> &str {
        "opencode"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenCodeCli
    }

    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse> {
        use tokio::io::AsyncWriteExt;

        let bin = resolve_cli_binary("opencode").ok_or_else(|| {
            anyhow!("OpenCode CLI (`opencode`) not found. Install with: npm i -g opencode-ai")
        })?;

        let combined_prompt = format!(
            "{}\n\nUser request:\n{}",
            req.system_prompt.trim(),
            req.user_prompt.trim()
        );

        let mut args: Vec<&str> = vec!["run", "--format", "json", "--archived"];
        let model_trimmed = req.model.trim();
        if !model_trimmed.is_empty() {
            args.push("--model");
            args.push(model_trimmed);
        }

        let mut cmd = spawn_cli_command(&bin, &args);
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().context("Failed spawning opencode CLI")?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(combined_prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }

        let output = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            child.wait_with_output(),
        )
        .await
        .map_err(|_| anyhow!("OpenCode CLI timed out after 90s"))??;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if !output.status.success() && stdout.trim().is_empty() {
            return Err(anyhow!(
                "OpenCode CLI exited {}: {}",
                output.status,
                stderr.trim()
            ));
        }

        let text = parse_opencode_ndjson(&stdout)?;
        Ok(ModelResponse {
            text,
            provider_id: "opencode".into(),
            model: req.model.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_opencode_ndjson_text_events() {
        let sample = r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"text","part":{"type":"text","text":"{\"spoken_reply\":\"Hello\"}"}}
{"type":"step_finish","part":{"type":"step-finish"}}"#;
        assert_eq!(
            parse_opencode_ndjson(sample).unwrap(),
            "{\"spoken_reply\":\"Hello\"}"
        );

        let empty_steps = r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"step_finish","part":{"type":"step-finish"}}"#;
        assert!(parse_opencode_ndjson(empty_steps).is_err());
    }

    #[test]
    fn parses_antigravity_json_response() {
        let sample = r#"{"status":"OK","response":"{\"spoken_reply\":\"Done\"}","usage":{"input":12}}"#;
        assert_eq!(
            parse_antigravity_json(sample).unwrap(),
            "{\"spoken_reply\":\"Done\"}"
        );

        let err_sample = r#"{"status":"ERROR","response":"","error":"invalid model selection"}"#;
        assert!(parse_antigravity_json(err_sample).is_err());
        assert_eq!(
            normalize_antigravity_model("Gemini 4 Hydrogen"),
            "Gemini Hydrogen (Medium)"
        );
    }
}
