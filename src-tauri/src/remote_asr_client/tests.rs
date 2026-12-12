use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0_u8; 4096];
    let mut content_length: Option<usize> = None;
    let mut header_end: Option<usize> = None;

    loop {
        let n = stream.read(&mut tmp).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);

        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let headers_str = String::from_utf8_lossy(&buf[..pos]);
                for line in headers_str.lines() {
                    if let Some((name, val)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            content_length = val.trim().parse().ok();
                        }
                    }
                }
            }
        }

        if let Some(hend) = header_end {
            let needed = hend + content_length.unwrap_or(0);
            if buf.len() >= needed {
                break;
            }
        }
    }

    String::from_utf8_lossy(&buf).into_owned()
}

async fn spawn_mock_server(status: &str, body: &str) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let handle = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let req = read_http_request(&mut stream).await;
        stream.write_all(response.as_bytes()).await.unwrap();
        req
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn encode_wav_pcm16_writes_valid_header_and_samples() {
    let wav = encode_wav_pcm16(&[0.0, 1.0, -1.0]).unwrap();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(wav.len(), 44 + 6);
}

#[test]
fn map_azure_locale_normalizes_codes() {
    assert_eq!(map_azure_locale("de"), "de-DE");
    assert_eq!(map_azure_locale("en"), "en-US");
    assert_eq!(map_azure_locale("zh-Hans"), "zh-CN");
    assert_eq!(map_azure_locale("en_GB"), "en-GB");
}

#[tokio::test]
async fn azure_speech_sends_multipart_and_parses_combined_phrases() {
    let (base_url, req_handle) = spawn_mock_server(
        "200 OK",
        r#"{"durationMilliseconds":100,"combinedPhrases":[{"text":"Hallo Welt"}]}"#,
    )
    .await;

    let profile = RemoteAsrProfile {
        id: "azure".to_string(),
        label: "Azure".to_string(),
        api_format: RemoteAsrApiFormat::AzureSpeech,
        base_url,
        model: "MAI-Transcribe-2.5".to_string(),
        api_version: Some("2025-10-15".to_string()),
        enabled: true,
    };

    let text = transcribe_remote(&profile, "secret-azure-key", &[0.1, -0.1], Some("de"))
        .await
        .unwrap();
    assert_eq!(text, "Hallo Welt");

    let raw_req = req_handle.await.unwrap();
    assert!(raw_req.contains("POST /speechtotext/transcriptions:transcribe?api-version=2025-10-15"));
    assert!(raw_req.to_ascii_lowercase().contains("ocp-apim-subscription-key: secret-azure-key"));
    assert!(raw_req.contains("MAI-Transcribe-2.5"));
    assert!(raw_req.contains("de-DE"));
}

#[tokio::test]
async fn openai_whisper_sends_bearer_and_parses_text() {
    let (base_url, req_handle) = spawn_mock_server("200 OK", r#"{"text":"Hello world"}"#).await;

    let profile = RemoteAsrProfile {
        id: "openai".to_string(),
        label: "OpenAI".to_string(),
        api_format: RemoteAsrApiFormat::OpenAiWhisper,
        base_url,
        model: "whisper-1".to_string(),
        api_version: None,
        enabled: true,
    };

    let text = transcribe_remote(&profile, "sk-test-123", &[0.1, 0.2], Some("en-US"))
        .await
        .unwrap();
    assert_eq!(text, "Hello world");

    let raw_req = req_handle.await.unwrap();
    assert!(raw_req.contains("POST /audio/transcriptions"));
    assert!(raw_req.to_ascii_lowercase().contains("authorization: bearer sk-test-123"));
    assert!(raw_req.contains("whisper-1"));
}

#[tokio::test]
async fn gemini_sends_inline_data_and_parses_candidates() {
    let (base_url, req_handle) = spawn_mock_server(
        "200 OK",
        r#"{"candidates":[{"content":{"parts":[{"text":"Servus Gemini"}]}}]}"#,
    )
    .await;

    let profile = RemoteAsrProfile {
        id: "gemini".to_string(),
        label: "Gemini".to_string(),
        api_format: RemoteAsrApiFormat::Gemini,
        base_url,
        model: "gemini-2.5-flash".to_string(),
        api_version: None,
        enabled: true,
    };

    let text = transcribe_remote(&profile, "gem-key-123", &[0.0, 0.5], None)
        .await
        .unwrap();
    assert_eq!(text, "Servus Gemini");

    let raw_req = req_handle.await.unwrap();
    assert!(raw_req.contains("POST /v1beta/models/gemini-2.5-flash:generateContent"));
    assert!(raw_req.to_ascii_lowercase().contains("x-goog-api-key: gem-key-123"));
    assert!(raw_req.contains(r#""mime_type":"audio/wav""#));
}

#[tokio::test]
async fn remote_error_returns_status_without_leaking_key() {
    let (base_url, _req_handle) = spawn_mock_server("401 Unauthorized", "invalid key").await;
    let profile = RemoteAsrProfile {
        id: "azure".to_string(),
        label: "Azure".to_string(),
        api_format: RemoteAsrApiFormat::AzureSpeech,
        base_url,
        model: "MAI-Transcribe-2.5".to_string(),
        api_version: None,
        enabled: true,
    };

    let err = transcribe_remote(&profile, "super-secret-token", &[0.1], None)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("401"));
    assert!(!err.contains("super-secret-token"));
}
