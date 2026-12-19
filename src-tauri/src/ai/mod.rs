//! Language models for transcript work: filler and retake detection, chapters and shorts.
//! OpenAI and OpenRouter both speak the OpenAI chat-completions API, so one client covers
//! them; only the base URL, key and model names differ. Fillers and retakes can also run on
//! the built-in local model (`local`), which needs no key and sends nothing anywhere.
//!
//! Only transcript text (words and pause lengths) is sent, never audio or video, and only
//! when the user asks for an AI pass.
pub mod candidates;
pub mod chapters;
pub mod client;
pub mod fillers;
pub mod local;
pub mod moments;
pub mod retention;
#[cfg(test)]
mod review_probe;
pub mod shorts;

use crate::secrets::KeySpec;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SETTINGS_FILE: &str = "ai.json";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AiProvider {
    #[default]
    OpenAi,
    OpenRouter,
}

impl AiProvider {
    pub fn base_url(self) -> &'static str {
        match self {
            AiProvider::OpenAi => "https://api.openai.com/v1",
            AiProvider::OpenRouter => "https://openrouter.ai/api/v1",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            AiProvider::OpenAi => "gpt-6-luna",
            AiProvider::OpenRouter => "openai/gpt-6-luna",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AiProvider::OpenAi => "OpenAI",
            AiProvider::OpenRouter => "OpenRouter",
        }
    }

    pub fn key_spec(self) -> KeySpec {
        match self {
            AiProvider::OpenAi => KeySpec {
                env: "OPENAI_API_KEY",
                name: "openai-api-key",
            },
            AiProvider::OpenRouter => KeySpec {
                env: "OPENROUTER_API_KEY",
                name: "openrouter-api-key",
            },
        }
    }
}

/// Who reviews fillers and retakes when the app does it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FillerEngine {
    /// The built-in model on this computer (Qwen3.5 4B): free and private.
    Local,
    /// The OpenRouter or OpenAI model below, on the user's key; the local model stands in
    /// while no key is set. The default: it misses fewer cuts and makes fewer wrong ones
    /// (docs/verification.md#speech-review-evaluation).
    #[default]
    Cloud,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    /// Who reviews fillers and retakes. Chapters and shorts always use `provider`.
    pub filler_engine: FillerEngine,
    pub provider: AiProvider,
    /// Model id for OpenAI; empty uses the default.
    pub openai_model: String,
    /// Model id for OpenRouter, e.g. `anthropic/claude-sonnet-4.5`; empty uses the default.
    pub openrouter_model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            filler_engine: FillerEngine::Cloud,
            provider: AiProvider::OpenAi,
            openai_model: String::new(),
            openrouter_model: String::new(),
        }
    }
}

impl AiSettings {
    pub fn validate(&self) -> Result<(), String> {
        for model in [&self.openai_model, &self.openrouter_model] {
            if model.len() > 128 || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err("A model id is one word of at most 128 characters".into());
            }
        }
        Ok(())
    }

    /// The model the current provider uses.
    pub fn model(&self) -> String {
        self.model_for(self.provider)
    }

    /// The model a provider uses: the one set for it, else its default.
    pub fn model_for(&self, provider: AiProvider) -> String {
        let chosen = match provider {
            AiProvider::OpenAi => &self.openai_model,
            AiProvider::OpenRouter => &self.openrouter_model,
        };
        if chosen.trim().is_empty() {
            provider.default_model().to_string()
        } else {
            chosen.trim().to_string()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    pub settings: AiSettings,
    /// The provider the AI passes use: the chosen one, or the other when only it has a key.
    pub in_use: AiProvider,
    /// Where each provider's key comes from: `keychain`, `file`, `environment`, or none.
    pub openai_key_source: Option<String>,
    pub openrouter_key_source: Option<String>,
    pub openai_default_model: String,
    pub openrouter_default_model: String,
    /// The local model is in this build, and downloaded.
    pub local_available: bool,
    pub local_present: bool,
    /// Download size of the local model, in bytes.
    pub local_model_bytes: u64,
}

pub fn load_settings(dir: &Path) -> AiSettings {
    crate::files::load_json::<AiSettings>(&dir.join(SETTINGS_FILE))
        .filter(|s| s.validate().is_ok())
        .unwrap_or_default()
}

pub fn save_settings(dir: &Path, settings: &AiSettings) -> Result<(), String> {
    settings.validate()?;
    crate::files::save_json(&dir.join(SETTINGS_FILE), settings)
}

pub fn settings_view(dir: &Path) -> AiSettingsView {
    let source = |provider: AiProvider| {
        crate::secrets::get(dir, provider.key_spec()).map(|(_, source)| source.to_string())
    };
    let settings = load_settings(dir);
    AiSettingsView {
        in_use: provider_in_use(dir, &settings),
        settings,
        openai_key_source: source(AiProvider::OpenAi),
        openrouter_key_source: source(AiProvider::OpenRouter),
        openai_default_model: AiProvider::OpenAi.default_model().into(),
        openrouter_default_model: AiProvider::OpenRouter.default_model().into(),
        local_available: local::compiled_in(),
        local_present: local::present(&local::default_dir()),
        local_model_bytes: local::MODEL_BYTES,
    }
}

/// The provider the AI passes use: the chosen one when its key is set, else the other one when
/// only that one has a key (an OpenRouter key alone runs the passes with the default OpenAI
/// choice), else the chosen one, whose missing key is then the one to ask for.
pub fn provider_in_use(dir: &Path, settings: &AiSettings) -> AiProvider {
    keyed(settings.provider, |p| {
        crate::secrets::get(dir, p.key_spec()).is_some()
    })
}

fn keyed(chosen: AiProvider, has: impl Fn(AiProvider) -> bool) -> AiProvider {
    let other = match chosen {
        AiProvider::OpenAi => AiProvider::OpenRouter,
        AiProvider::OpenRouter => AiProvider::OpenAi,
    };
    if !has(chosen) && has(other) {
        other
    } else {
        chosen
    }
}

/// A client for the provider in use, or a message saying which key to add.
pub fn client_from_settings(dir: &Path) -> Result<client::ChatClient, String> {
    let settings = load_settings(dir);
    let provider = provider_in_use(dir, &settings);
    let (key, _) = crate::secrets::get(dir, provider.key_spec()).ok_or_else(|| {
        format!(
            "Add your {} API key first: in the Transcript panel, open settings (the gear) and fill in AI review",
            provider.label()
        )
    })?;
    client::ChatClient::new(provider, key, settings.model_for(provider))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_defaults_and_models() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_settings(dir.path()), AiSettings::default());
        assert_eq!(AiSettings::default().model(), "gpt-6-luna");
        let settings = AiSettings {
            filler_engine: FillerEngine::Cloud,
            provider: AiProvider::OpenRouter,
            openai_model: String::new(),
            openrouter_model: "anthropic/claude-sonnet-4.5".into(),
        };
        save_settings(dir.path(), &settings).unwrap();
        assert_eq!(load_settings(dir.path()), settings);
        assert_eq!(settings.model(), "anthropic/claude-sonnet-4.5");
        let json = std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
        assert!(json.contains("\"provider\": \"openRouter\""));
        assert!(!json.to_lowercase().contains("key"));
        let bad = AiSettings {
            openai_model: "gpt 4".into(),
            ..AiSettings::default()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn the_passes_use_the_provider_that_has_a_key() {
        use AiProvider::*;
        let only = |p: AiProvider| move |q: AiProvider| q == p;
        assert_eq!(keyed(OpenAi, only(OpenRouter)), OpenRouter);
        assert_eq!(keyed(OpenRouter, only(OpenAi)), OpenAi);
        assert_eq!(
            keyed(OpenAi, |_| true),
            OpenAi,
            "the chosen one wins when both are set"
        );
        assert_eq!(
            keyed(OpenRouter, |_| false),
            OpenRouter,
            "no key: ask for the chosen one"
        );
        let settings = AiSettings {
            openrouter_model: "anthropic/claude-sonnet-4.5".into(),
            ..AiSettings::default()
        };
        assert_eq!(
            settings.model_for(OpenRouter),
            "anthropic/claude-sonnet-4.5"
        );
        assert_eq!(settings.model_for(OpenAi), "gpt-6-luna");
    }
}
