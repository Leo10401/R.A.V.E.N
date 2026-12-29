pub mod adapters;
pub mod discovery;
pub mod vault;

pub use discovery::{
    default_models_for, llm_provider_options, verify_and_fetch_models, KeyHealth,
};

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub mime_type: String,
    pub base64_data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRequest {
    pub system_prompt: String,
    pub user_prompt: String,
    pub images: Vec<ImageAttachment>,
    pub model: String,
    pub max_tokens: u32,
    pub temperature: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelResponse {
    pub text: String,
    pub provider_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
    Groq,
    OpenRouter,
    OllamaLocal,
    AntigravityCli,
    OpenCodeCli,
    OpenAiCompatible,
}

#[async_trait]
pub trait ModelProvider: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> ProviderKind;
    fn supports_native_audio(&self) -> bool {
        false
    }
    async fn complete(&self, req: &ModelRequest) -> Result<ModelResponse>;
}

pub use adapters::{
    resolve_cli_binary, transcribe_with_gemini, transcribe_with_groq, AnthropicProvider,
    AntigravityCliProvider, GeminiProvider, OpenAiCompatibleProvider, OpenCodeCliProvider,
    ProviderRegistry,
};
pub use vault::KeyVault;
