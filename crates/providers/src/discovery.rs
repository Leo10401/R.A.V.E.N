use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyHealth {
    NotSet,
    Checking,
    Live { model_count: usize },
    Invalid { reason: String },
}

/// Curated fallback models shown before live verification completes.
pub fn default_models_for(slot_id: &str) -> Vec<String> {
    match slot_id {
        // --- Live Voice / Realtime APIs (separate from normal LLM APIs) ---
        "gemini_live" => vec![
            "gemini-2.0-flash-live-001".into(),
            "gemini-2.5-flash-preview-native-audio-dialog".into(),
            "gemini-2.5-flash".into(),
        ],
        "groq_live" => vec![
            "whisper-large-v3-turbo".into(),
            "whisper-large-v3".into(),
            "distil-whisper-large-v3-en".into(),
        ],
        "openai_live" => vec![
            "gpt-4o-realtime-preview".into(),
            "gpt-4o-mini-realtime-preview".into(),
        ],
        "kokoro_cpu" => vec![
            "af_heart".into(),
            "af_bella".into(),
            "af_nicole".into(),
            "am_adam".into(),
            "am_michael".into(),
            "bf_emma".into(),
        ],
        // --- Normal LLM / Vision APIs ---
        "openai" => vec![
            "gpt-4o".into(),
            "gpt-4o-mini".into(),
            "o3-mini".into(),
        ],
        "anthropic" => vec![
            "claude-sonnet-4-20250514".into(),
            "claude-3-7-sonnet-latest".into(),
            "claude-3-5-haiku-latest".into(),
        ],
        "gemini" => vec![
            "gemini-3.5-flash-lite".into(),
            "gemini-2.5-flash-lite".into(),
            "gemini-2.5-flash".into(),
            "gemini-2.5-pro".into(),
            "gemini-2.0-flash".into(),
        ],
        "groq" => vec![
            "llama-3.3-70b-versatile".into(),
            "llama-3.1-8b-instant".into(),
            "meta-llama/llama-4-scout-17b-16e-instruct".into(),
        ],
        "openrouter" => vec![
            "qwen/qwen2.5-vl-72b-instruct:free".into(),
            "google/gemini-2.0-flash-exp:free".into(),
            "meta-llama/llama-3.3-70b-instruct:free".into(),
        ],
        "ollama" => vec![
            "qwen2.5vl:7b".into(),
            "qwen2.5-omni:7b".into(),
            "llama3.2-vision:11b".into(),
        ],
        "antigravity" => vec![
            "Gemini Hydrogen (Medium)".into(),
            "Gemini Hydrogen (Low)".into(),
            "Gemini Hydrogen (High)".into(),
            "Gemini Hydrogen (XHigh)".into(),
            "Gemini Carbon (Medium)".into(),
            "Gemini Carbon (Low)".into(),
            "Gemini Carbon (High)".into(),
            "Gemini Neon (Medium)".into(),
            "Gemini Neon (Low)".into(),
            "Gemini Neon (High)".into(),
            "Gemini Neon (XHigh)".into(),
            "Gemini Helium (Medium)".into(),
            "Gemini Helium (Low)".into(),
            "Gemini Helium (High)".into(),
            "Gemini Helium (XHigh)".into(),
            "Orchestrator (Neon)".into(),
            "Orchestrator (Carbon)".into(),
            "Claude Sonnet 5.5 (Medium)".into(),
            "Claude Sonnet 5.5 (Low)".into(),
            "Claude Sonnet 5.5 (High)".into(),
            "Claude Opus 5.5 (Medium)".into(),
            "Claude Opus 5.5 (Low)".into(),
            "Claude Opus 5.5 (High)".into(),
        ],
        "opencode" => vec![
            "opencode/deepseek-v4.1-flash-free".into(),
            "opencode/nemotron-3.5-super-vl-free".into(),
            "opencode/mimo-v2.6-flash-free".into(),
            "opencode/big-pickle".into(),
        ],
        _ => vec![],
    }
}

/// Normal LLM provider IDs selectable in NOCA Role Dropdowns.
pub fn llm_provider_options() -> Vec<String> {
    vec![
        "antigravity".into(),
        "opencode".into(),
        "gemini".into(),
        "groq".into(),
        "openrouter".into(),
        "openai".into(),
        "anthropic".into(),
        "ollama".into(),
    ]
}

/// Verifies an API key (or local Ollama URL) against the live provider endpoint and returns
/// the exact list of models available on that key!
pub async fn verify_and_fetch_models(
    slot_id: &str,
    api_key_or_url: &str,
) -> Result<Vec<String>> {
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    match slot_id {
        "gemini_live" | "gemini" => {
            let url = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100";
            let resp = client
                .get(url)
                .header("x-goog-api-key", api_key_or_url.trim())
                .send()
                .await?;
            let status = resp.status();
            let body: Value = resp.json().await?;
            if !status.is_success() {
                let msg = body["error"]["message"]
                    .as_str()
                    .unwrap_or("Authentication failed");
                return Err(anyhow!("HTTP {}: {}", status.as_u16(), msg));
            }

            let is_live = slot_id == "gemini_live";
            let mut models = Vec::new();
            if let Some(arr) = body["models"].as_array() {
                for m in arr {
                    let name = m["name"]
                        .as_str()
                        .unwrap_or_default()
                        .trim_start_matches("models/");
                    if name.is_empty() {
                        continue;
                    }
                    let methods: Vec<&str> = m["supportedGenerationMethods"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                        .unwrap_or_default();

                    if is_live {
                        if methods.contains(&"bidiGenerateContent")
                            || name.contains("live")
                            || name.contains("audio")
                            || name.contains("flash")
                        {
                            models.push(name.to_string());
                        }
                    } else if methods.contains(&"generateContent") && !name.contains("embedding") {
                        models.push(name.to_string());
                    }
                }
            }
            models.sort();
            models.dedup();
            if models.is_empty() {
                return Err(anyhow!("Key valid, but 0 compatible Gemini models returned"));
            }
            Ok(models)
        }

        "groq_live" | "groq" => {
            let resp = client
                .get("https://api.groq.com/openai/v1/models")
                .bearer_auth(api_key_or_url.trim())
                .send()
                .await?;
            let status = resp.status();
            let body: Value = resp.json().await?;
            if !status.is_success() {
                let msg = body["error"]["message"]
                    .as_str()
                    .unwrap_or("Invalid Groq key");
                return Err(anyhow!("HTTP {}: {}", status.as_u16(), msg));
            }

            let is_live = slot_id == "groq_live";
            let mut models = Vec::new();
            if let Some(arr) = body["data"].as_array() {
                for m in arr {
                    let id = m["id"].as_str().unwrap_or_default();
                    if id.is_empty() {
                        continue;
                    }
                    let is_audio = id.contains("whisper") || id.contains("tts") || id.contains("playai");
                    if (is_live && is_audio) || (!is_live && !is_audio) {
                        models.push(id.to_string());
                    }
                }
            }
            models.sort();
            if models.is_empty() {
                models = default_models_for(slot_id);
            }
            Ok(models)
        }

        "openai_live" | "openai" => {
            let resp = client
                .get("https://api.openai.com/v1/models")
                .bearer_auth(api_key_or_url.trim())
                .send()
                .await?;
            let status = resp.status();
            let body: Value = resp.json().await?;
            if !status.is_success() {
                let msg = body["error"]["message"]
                    .as_str()
                    .unwrap_or("Invalid OpenAI key");
                return Err(anyhow!("HTTP {}: {}", status.as_u16(), msg));
            }

            let is_live = slot_id == "openai_live";
            let mut models = Vec::new();
            if let Some(arr) = body["data"].as_array() {
                for m in arr {
                    let id = m["id"].as_str().unwrap_or_default();
                    if is_live {
                        if id.contains("realtime") || id.contains("audio") {
                            models.push(id.to_string());
                        }
                    } else if (id.starts_with("gpt-")
                        || id.starts_with("o1")
                        || id.starts_with("o3")
                        || id.starts_with("o4")
                        || id.starts_with("computer-use"))
                        && !id.contains("realtime")
                        && !id.contains("audio")
                    {
                        models.push(id.to_string());
                    }
                }
            }
            models.sort();
            if models.is_empty() {
                models = default_models_for(slot_id);
            }
            Ok(models)
        }

        "anthropic" => {
            let resp = client
                .get("https://api.anthropic.com/v1/models")
                .header("x-api-key", api_key_or_url.trim())
                .header("anthropic-version", "2023-06-01")
                .send()
                .await?;
            let status = resp.status();
            let body: Value = resp.json().await?;
            if !status.is_success() {
                let msg = body["error"]["message"]
                    .as_str()
                    .unwrap_or("Invalid Anthropic key");
                return Err(anyhow!("HTTP {}: {}", status.as_u16(), msg));
            }

            let mut models = Vec::new();
            if let Some(arr) = body["data"].as_array() {
                for m in arr {
                    if let Some(id) = m["id"].as_str() {
                        models.push(id.to_string());
                    }
                }
            }
            if models.is_empty() {
                models = default_models_for("anthropic");
            }
            Ok(models)
        }

        "openrouter" => {
            // 1. Verify the key itself via /api/v1/key (since /models is public on OpenRouter)
            let auth_resp = client
                .get("https://openrouter.ai/api/v1/key")
                .bearer_auth(api_key_or_url.trim())
                .send()
                .await?;
            if !auth_resp.status().is_success() {
                return Err(anyhow!(
                    "HTTP {}: Invalid OpenRouter API key",
                    auth_resp.status().as_u16()
                ));
            }

            // 2. Fetch live model catalog (prioritizing :free models first for fast browsing)
            let resp = client
                .get("https://openrouter.ai/api/v1/models")
                .bearer_auth(api_key_or_url.trim())
                .send()
                .await?;
            let body: Value = resp.json().await?;
            let mut free_models = Vec::new();
            let mut paid_models = Vec::new();
            if let Some(arr) = body["data"].as_array() {
                for m in arr {
                    if let Some(id) = m["id"].as_str() {
                        if id.ends_with(":free") {
                            free_models.push(id.to_string());
                        } else {
                            paid_models.push(id.to_string());
                        }
                    }
                }
            }
            free_models.sort();
            paid_models.sort();
            free_models.extend(paid_models);
            if free_models.is_empty() {
                free_models = default_models_for("openrouter");
            }
            Ok(free_models)
        }

        "ollama" => {
            let base = api_key_or_url.trim().trim_end_matches('/');
            let url = format!("{base}/models");
            let resp = client.get(&url).send().await?;
            if !resp.status().is_success() {
                return Err(anyhow!("Ollama returned HTTP {}", resp.status().as_u16()));
            }
            let body: Value = resp.json().await?;
            let mut models = Vec::new();
            if let Some(arr) = body["data"].as_array() {
                for m in arr {
                    if let Some(id) = m["id"].as_str() {
                        models.push(id.to_string());
                    }
                }
            }
            if models.is_empty() {
                return Err(anyhow!("Ollama is live, but 0 models pulled yet (`ollama pull ...`)"));
            }
            Ok(models)
        }

        "antigravity" => {
            let bin = crate::resolve_cli_binary("agy").ok_or_else(|| {
                anyhow!("agy CLI not installed (run: irm https://antigravity.google/cli/install.ps1 | iex)")
            })?;
            let mut cmd = build_hidden_cmd(&bin, &["--version"]);
            let output = tokio::time::timeout(Duration::from_secs(10), cmd.output())
                .await
                .map_err(|_| anyhow!("agy --version timed out"))??;
            if !output.status.success() {
                return Err(anyhow!("agy CLI found but returned error — run `agy` to sign in"));
            }
            Ok(default_models_for("antigravity"))
        }

        "opencode" => {
            let bin = crate::resolve_cli_binary("opencode").ok_or_else(|| {
                anyhow!("opencode CLI not installed (run: npm i -g opencode-ai)")
            })?;
            let mut cmd = build_hidden_cmd(&bin, &["models"]);
            let output = tokio::time::timeout(Duration::from_secs(15), cmd.output())
                .await
                .map_err(|_| anyhow!("opencode models timed out"))??;
            if !output.status.success() {
                let err = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!("opencode models failed: {}", err.trim()));
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mut models: Vec<String> = stdout
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty() && l.contains('/') && !l.contains(' '))
                .map(|l| l.to_string())
                .collect();
            models.dedup();
            if models.is_empty() {
                models = default_models_for("opencode");
            }
            Ok(models)
        }

        other => Err(anyhow!("Unknown provider slot: {other}")),
    }
}

fn build_hidden_cmd(bin: &std::path::Path, args: &[&str]) -> tokio::process::Command {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let is_batch = bin
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
            .unwrap_or(false);
        let mut cmd = if is_batch {
            let mut c = tokio::process::Command::new("cmd");
            c.arg("/C").arg(bin).args(args);
            c
        } else {
            let mut c = tokio::process::Command::new(bin);
            c.args(args);
            c
        };
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.kill_on_drop(true);
        cmd
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = tokio::process::Command::new(bin);
        cmd.args(args);
        cmd.kill_on_drop(true);
        cmd
    }
}
