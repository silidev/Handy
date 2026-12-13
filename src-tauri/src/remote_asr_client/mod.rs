use crate::settings::{RemoteAsrApiFormat, RemoteAsrProfile};
use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use hound::{SampleFormat, WavSpec, WavWriter};
use log::{debug, error};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use std::io::Cursor;
use std::sync::OnceLock;
use std::time::Duration;

const DEFAULT_AZURE_API_VERSION: &str = "2025-10-15";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

pub fn is_loopback(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn shared_client(base_url: &str) -> Result<&'static reqwest::Client> {
    static PROXIED: OnceLock<reqwest::Client> = OnceLock::new();
    static DIRECT: OnceLock<reqwest::Client> = OnceLock::new();
    let direct = is_loopback(base_url);
    let cell = if direct { &DIRECT } else { &PROXIED };
    if let Some(client) = cell.get() {
        return Ok(client);
    }
    let mut builder = reqwest::Client::builder()
        .pool_idle_timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .timeout(REQUEST_TIMEOUT);
    if direct {
        builder = builder.no_proxy();
    }
    let client = builder
        .build()
        .map_err(|e| anyhow!("Failed to build HTTP client: {e}"))?;
    Ok(cell.get_or_init(|| client))
}

fn sanitized_url_for_log(url: &str) -> String {
    reqwest::Url::parse(url)
        .map(|mut u| {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_query(None);
            u.set_fragment(None);
            u.to_string()
        })
        .unwrap_or_else(|_| "<invalid URL>".to_string())
}

pub fn validate_profile(profile: &RemoteAsrProfile, api_key: &str) -> Result<()> {
    let base_url = profile.base_url.trim();
    if base_url.is_empty() {
        return Err(anyhow!("Remote ASR profile '{}' has an empty Base URL", profile.label));
    }
    reqwest::Url::parse(base_url)
        .map_err(|e| anyhow!("Remote ASR profile '{}' has an invalid Base URL: {e}", profile.label))?;
    if profile.model.trim().is_empty() {
        return Err(anyhow!("Remote ASR profile '{}' has an empty model name", profile.label));
    }
    if api_key.trim().is_empty() && !is_loopback(base_url) {
        return Err(anyhow!("Remote ASR profile '{}' is missing an API key", profile.label));
    }
    Ok(())
}

pub fn encode_wav_pcm16(samples: &[f32]) -> Result<Vec<u8>> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::with_capacity(44 + samples.len() * 2));
    {
        let mut writer = WavWriter::new(&mut cursor, spec)
            .map_err(|e| anyhow!("Failed to create WAV writer: {e}"))?;
        for &s in samples {
            let clamped = s.clamp(-1.0, 1.0);
            let sample_i16 = (clamped * i16::MAX as f32).round() as i16;
            writer
                .write_sample(sample_i16)
                .map_err(|e| anyhow!("Failed to write WAV sample: {e}"))?;
        }
        writer
            .finalize()
            .map_err(|e| anyhow!("Failed to finalize WAV buffer: {e}"))?;
    }
    Ok(cursor.into_inner())
}

pub fn map_azure_locale(lang: &str) -> String {
    let normalized = lang.trim().replace('_', "-");
    if normalized.contains('-') {
        return match normalized.as_str() {
            "zh-Hans" => "zh-CN".to_string(),
            "zh-Hant" => "zh-TW".to_string(),
            _ => normalized,
        };
    }
    match normalized.to_ascii_lowercase().as_str() {
        "de" => "de-DE",
        "en" => "en-US",
        "fr" => "fr-FR",
        "es" => "es-ES",
        "it" => "it-IT",
        "pt" => "pt-PT",
        "nl" => "nl-NL",
        "pl" => "pl-PL",
        "ru" => "ru-RU",
        "ja" => "ja-JP",
        "ko" => "ko-KR",
        "zh" => "zh-CN",
        "ar" => "ar-SA",
        "tr" => "tr-TR",
        "sv" => "sv-SE",
        "da" => "da-DK",
        "no" | "nb" => "nb-NO",
        "fi" => "fi-FI",
        "uk" => "uk-UA",
        "cs" => "cs-CZ",
        "hi" => "hi-IN",
        other => return other.to_string(),
    }
    .to_string()
}

/// Synchronous entry point for callers that may already run on a tokio worker
/// (a nested `block_on` would panic). The request runs on a dedicated runtime
/// that also owns the pooled HTTP connections; the caller blocks on a channel.
pub fn transcribe_remote_blocking(
    profile: &RemoteAsrProfile,
    api_key: &str,
    samples: &[f32],
    language: Option<&str>,
) -> Result<String> {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    let rt = match RUNTIME.get() {
        Some(rt) => rt,
        None => {
            let built = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("remote-asr")
                .enable_all()
                .build()
                .map_err(|e| anyhow!("Failed to start remote ASR runtime: {e}"))?;
            RUNTIME.get_or_init(|| built)
        }
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let profile = profile.clone();
    let api_key = api_key.to_string();
    let samples = samples.to_vec();
    let language = language.map(str::to_string);
    rt.spawn(async move {
        let result = transcribe_remote(&profile, &api_key, &samples, language.as_deref()).await;
        let _ = tx.send(result);
    });
    rx.recv()
        .map_err(|_| anyhow!("Remote ASR task ended unexpectedly"))?
}

pub async fn transcribe_remote(
    profile: &RemoteAsrProfile,
    api_key: &str,
    samples: &[f32],
    language: Option<&str>,
) -> Result<String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    validate_profile(profile, api_key)?;
    let wav_bytes = encode_wav_pcm16(samples)?;
    let lang = language
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "auto");

    match profile.api_format {
        RemoteAsrApiFormat::AzureSpeech => transcribe_azure(profile, api_key, wav_bytes, lang).await,
        RemoteAsrApiFormat::OpenAiWhisper => transcribe_openai(profile, api_key, wav_bytes, lang).await,
        RemoteAsrApiFormat::Gemini => transcribe_gemini(profile, api_key, wav_bytes, lang).await,
    }
}

#[derive(Deserialize)]
struct AzureResponse {
    #[serde(rename = "combinedPhrases", default)]
    combined_phrases: Vec<AzurePhrase>,
}

#[derive(Deserialize)]
struct AzurePhrase {
    #[serde(default)]
    text: String,
}

async fn transcribe_azure(
    profile: &RemoteAsrProfile,
    api_key: &str,
    wav_bytes: Vec<u8>,
    language: Option<&str>,
) -> Result<String> {
    let base_url = profile.base_url.trim().trim_end_matches('/');
    let api_version = profile
        .api_version
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(DEFAULT_AZURE_API_VERSION);
    let url = format!("{base_url}/speechtotext/transcriptions:transcribe?api-version={api_version}");
    debug!("Sending Azure Speech request to {}", sanitized_url_for_log(&url));

    let mut definition = serde_json::json!({
        "enhancedMode": {
            "enabled": true,
            "model": profile.model.trim()
        }
    });
    if let Some(lang) = language {
        let locale = map_azure_locale(lang);
        definition["locales"] = serde_json::json!([locale]);
    }

    let audio_part = Part::bytes(wav_bytes)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| anyhow!("Failed to build audio multipart part: {e}"))?;
    let form = Form::new()
        .part("audio", audio_part)
        .text("definition", definition.to_string());

    let mut headers = HeaderMap::new();
    if !api_key.trim().is_empty() {
        let key_val = HeaderValue::from_str(api_key.trim())
            .map_err(|e| anyhow!("Invalid Azure API key header: {e}"))?;
        headers.insert("Ocp-Apim-Subscription-Key", key_val);
    }

    let response = shared_client(base_url)?
        .post(&url)
        .headers(headers)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Azure Speech request failed: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.text().await.unwrap_or_default();
        error!("Azure Speech API error {status}: {err_body}");
        return Err(anyhow!("Azure Speech API error ({status}): {err_body}"));
    }

    let parsed: AzureResponse = response
        .json()
        .await
        .map_err(|e| anyhow!("Failed to parse Azure Speech response: {e}"))?;
    let text = parsed
        .combined_phrases
        .into_iter()
        .map(|p| p.text.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Ok(text)
}

#[derive(Deserialize)]
struct OpenAiTranscriptionResponse {
    #[serde(default)]
    text: String,
}

async fn transcribe_openai(
    profile: &RemoteAsrProfile,
    api_key: &str,
    wav_bytes: Vec<u8>,
    language: Option<&str>,
) -> Result<String> {
    let base_url = profile.base_url.trim().trim_end_matches('/');
    let url = format!("{base_url}/audio/transcriptions");
    debug!("Sending OpenAI-compatible ASR request to {}", sanitized_url_for_log(&url));

    let file_part = Part::bytes(wav_bytes)
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .map_err(|e| anyhow!("Failed to build audio multipart part: {e}"))?;
    let mut form = Form::new()
        .part("file", file_part)
        .text("model", profile.model.trim().to_string());
    if let Some(lang) = language {
        let base_lang = lang.split(&['-', '_'][..]).next().unwrap_or(lang);
        form = form.text("language", base_lang.to_string());
    }

    let mut headers = HeaderMap::new();
    if !api_key.trim().is_empty() {
        let auth_val = HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
            .map_err(|e| anyhow!("Invalid API key header: {e}"))?;
        headers.insert(AUTHORIZATION, auth_val);
    }

    let response = shared_client(base_url)?
        .post(&url)
        .headers(headers)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("OpenAI ASR request failed: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.text().await.unwrap_or_default();
        error!("OpenAI ASR API error {status}: {err_body}");
        return Err(anyhow!("OpenAI ASR API error ({status}): {err_body}"));
    }

    let parsed: OpenAiTranscriptionResponse = response
        .json()
        .await
        .map_err(|e| anyhow!("Failed to parse OpenAI ASR response: {e}"))?;
    Ok(parsed.text.trim().to_string())
}

#[derive(Deserialize)]
struct GeminiResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
    #[serde(rename = "promptFeedback")]
    prompt_feedback: Option<GeminiPromptFeedback>,
}

#[derive(Deserialize)]
struct GeminiPromptFeedback {
    #[serde(rename = "blockReason")]
    block_reason: Option<String>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiContent>,
}

#[derive(Deserialize)]
struct GeminiContent {
    #[serde(default)]
    parts: Vec<GeminiPart>,
}

#[derive(Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

async fn transcribe_gemini(
    profile: &RemoteAsrProfile,
    api_key: &str,
    wav_bytes: Vec<u8>,
    language: Option<&str>,
) -> Result<String> {
    let base_url = profile.base_url.trim().trim_end_matches('/');
    let model = profile.model.trim();
    let url = format!("{base_url}/v1beta/models/{model}:generateContent");
    debug!("Sending Gemini ASR request to {}", sanitized_url_for_log(&url));

    let prompt = match language {
        Some(lang) => format!(
            "Transcribe this audio verbatim. Output only the spoken text with no commentary or formatting. If there is no speech, output an empty string. The spoken language is {lang}."
        ),
        None => "Transcribe this audio verbatim. Output only the spoken text with no commentary or formatting. If there is no speech, output an empty string.".to_string(),
    };
    let encoded_audio = BASE64.encode(&wav_bytes);
    let body = serde_json::json!({
        "contents": [{
            "parts": [
                { "text": prompt },
                { "inline_data": { "mime_type": "audio/wav", "data": encoded_audio } }
            ]
        }],
        "generationConfig": {
            "temperature": 0.0
        }
    });

    let mut headers = HeaderMap::new();
    if !api_key.trim().is_empty() {
        let key_val = HeaderValue::from_str(api_key.trim())
            .map_err(|e| anyhow!("Invalid Gemini API key header: {e}"))?;
        headers.insert("x-goog-api-key", key_val);
    }

    let response = shared_client(base_url)?
        .post(&url)
        .headers(headers)
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow!("Gemini ASR request failed: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.text().await.unwrap_or_default();
        error!("Gemini ASR API error {status}: {err_body}");
        return Err(anyhow!("Gemini ASR API error ({status}): {err_body}"));
    }

    let parsed: GeminiResponse = response
        .json()
        .await
        .map_err(|e| anyhow!("Failed to parse Gemini ASR response: {e}"))?;
    if let Some(reason) = parsed.prompt_feedback.and_then(|f| f.block_reason) {
        return Err(anyhow!("Gemini blocked the request: {reason}"));
    }
    let text = parsed
        .candidates
        .into_iter()
        .next()
        .and_then(|c| c.content)
        .map(|c| {
            c.parts
                .into_iter()
                .filter_map(|p| p.text)
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    Ok(text.trim().to_string())
}

#[cfg(test)]
mod tests;
