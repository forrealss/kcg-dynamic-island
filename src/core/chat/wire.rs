//! Bentuk permintaan dan jawaban tiap penyedia AI. Tidak ada sambungan di sini, jadi semuanya bisa diuji dengan contoh.
use super::{Failure, Fault, Model, Turn};
use crate::settings::ChatProvider::{self, Claude, Gemini, OpenAi, OpenRouter};
use serde_json::{Value, json};
use std::cmp::Reverse;

/// Satu permintaan HTTPS yang siap dikirim. Kuncinya hanya ada di header, supaya tidak pernah tercatat bersama alamatnya.
pub struct Ask {
    pub method: &'static str,
    pub host: &'static str,
    pub path: String,
    pub headers: String,
    pub body: Vec<u8>,
}

fn ask(p: ChatProvider, key: &str, method: &'static str, path: &str) -> Ask {
    let (host, base) = match p {
        Claude => ("api.anthropic.com", "/v1"),
        OpenAi => ("api.openai.com", "/v1"),
        Gemini => ("generativelanguage.googleapis.com", "/v1beta"),
        OpenRouter => ("openrouter.ai", "/api/v1"),
    };
    let headers = match p {
        Claude => format!("x-api-key: {key}\r\nanthropic-version: 2026-10-21\r\n"),
        OpenAi | OpenRouter => format!("Authorization: Bearer {key}\r\n"),
        Gemini => format!("x-goog-api-key: {key}\r\nApi-Revision: 2026-05-20\r\n"),
    };
    Ask { method, host, path: format!("{base}{path}"), headers, body: vec![] }
}

// Menjawab obrolan singkat tidak butuh berpikir panjang; model lama tidak mengenal pengaturan ini.
fn takes_effort(model: &str) -> bool {
    model.contains("-5") && !model.contains("4-5") || ["4-6", "4-7", "4-8"].iter().any(|v| model.contains(v))
}
// Bila pengaman menolak pertanyaan yang sebenarnya wajar, API mencoba model pengganti yang disarankan.
fn takes_fallback(model: &str) -> bool {
    ["claude-fable-5-2", "claude-fable-5-1", "claude-opus-5-6", "claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-6", "claude-sonnet-5-5"].contains(&model)
}

/// Pertanyaan yang jawabannya mengalir. `turns` seluruh percakapan; yang terakhir selalu pertanyaan pengguna.
pub fn question(p: ChatProvider, key: &str, model: &str, system: &str, turns: &[Turn]) -> Ask {
    let plain = || turns.iter().map(|t| json!({ "role": if t.by_user { "user" } else { "assistant" }, "content": t.text })).collect::<Vec<_>>();
    let path = match p {
        Claude => "/messages?beta=true",
        OpenAi | OpenRouter => "/responses",
        Gemini => "/interactions?alt=sse",
    };
    let mut a = ask(p, key, "POST", path);
    a.headers.push_str("Content-Type: application/json; charset=utf-8\r\n");
    let body = match p {
        Claude => {
            let mut body = json!({ "model": model, "max_tokens": 16000, "system": system, "messages": plain(), "stream": true });
            if takes_effort(model) {
                body["output_config"] = json!({ "effort": "low" });
            }
            if takes_fallback(model) {
                body["fallbacks"] = json!("default");
                a.headers.push_str("anthropic-beta: server-side-fallback-2026-07-01\r\n");
            }
            body
        }
        OpenAi | OpenRouter => {
            let mut body = json!({ "model": model, "instructions": system, "stream": true, "input": plain() });
            if p == OpenAi {
                body["store"] = json!(false); // percakapan tidak ditinggal di server
            }
            body
        }
        Gemini => {
            let input: Vec<_> = turns.iter().map(|t| json!({ "type": if t.by_user { "user_input" } else { "model_output" }, "content": [{ "type": "text", "text": t.text }] })).collect();
            json!({ "model": model, "system_instruction": system, "stream": true, "store": false, "input": input })
        }
    };
    a.body = body.to_string().into_bytes();
    a
}

/// Untuk penyedia yang daftar modelnya terbuka untuk umum, jadi tidak membuktikan kuncinya sah.
pub fn key_check(p: ChatProvider, key: &str) -> Option<Ask> {
    (p == OpenRouter).then(|| ask(p, key, "GET", "/key"))
}
/// Daftar model; `after` model terakhir dari halaman sebelumnya.
pub fn models(p: ChatProvider, key: &str, after: Option<&str>) -> Ask {
    let path = match (p, after) {
        (Claude, Some(id)) => format!("/models?limit=1000&after_id={}", crate::win::http::escape(id)),
        (Claude, None) => "/models?limit=1000".into(),
        (Gemini, _) => "/models?pageSize=200".into(),
        _ => "/models".into(),
    };
    ask(p, key, "GET", &path)
}

/// Pemotong Server-Sent Events.
#[derive(Default)]
pub struct Events {
    rest: Vec<u8>,
    data: Option<String>,
}

impl Events {
    /// Isi `data` dari setiap kejadian yang sudah lengkap setelah potongan ini datang.
    pub fn push(&mut self, part: &[u8]) -> Vec<String> {
        self.rest.extend_from_slice(part);
        let (mut out, mut from) = (vec![], 0);
        while let Some(n) = self.rest[from..].iter().position(|b| *b == b'\n') {
            let line = String::from_utf8_lossy(&self.rest[from..from + n]);
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                out.extend(self.data.take());
            } else if let Some(d) = line.strip_prefix("data:") {
                let d = d.strip_prefix(' ').unwrap_or(d);
                match &mut self.data {
                    Some(all) => {
                        all.push('\n');
                        all.push_str(d);
                    }
                    None => self.data = Some(d.to_owned()),
                }
            }
            from += n + 1;
        }
        self.rest.drain(..from);
        out
    }
}

/// Nilai teks atau angka; kosong bila tidak ada.
fn word(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn kind<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// Potongan teks dari satu kejadian; None bila kejadiannya bukan teks jawaban.
pub fn text(p: ChatProvider, data: &Value) -> Result<Option<&str>, Failure> {
    let stopped = |source: &Value| {
        let (code, detail) = error(source);
        Failure { fault: classify(0, &code), detail }
    };
    match p {
        Claude => match kind(data, "type") {
            "content_block_delta" if kind(&data["delta"], "type") == "text_delta" => Ok(data["delta"]["text"].as_str()),
            "message_delta" => match kind(&data["delta"], "stop_reason") {
                "refusal" => Err(Fault::Refused.into()),
                "max_tokens" => Err(Fault::CutOff.into()),
                _ => Ok(None),
            },
            "error" => Err(match kind(&data["error"], "type") {
                "overloaded_error" | "api_error" => Fault::Overloaded,
                "rate_limit_error" => Fault::RateLimited,
                _ => Fault::Unknown,
            }
            .into()),
            _ => Ok(None),
        },
        OpenAi | OpenRouter => match kind(data, "type") {
            "response.output_text.delta" => Ok(data["delta"].as_str()),
            "response.refusal.delta" => Err(Fault::Refused.into()),
            "response.failed" if data.get("response").is_some() => Err(stopped(&data["response"])),
            "response.incomplete" => Err(Fault::CutOff.into()),
            "error" => Err(stopped(data)),
            _ => Ok(None),
        },
        Gemini => match kind(data, "event_type") {
            "step.delta" if kind(&data["delta"], "type") == "text" => Ok(data["delta"]["text"].as_str()),
            "error" => Err(stopped(data)),
            _ => Ok(None),
        },
    }
}

/// Kode dan pesan galat dari jawaban penyedia.
fn error(root: &Value) -> (String, String) {
    let e = root.get("error").unwrap_or(root);
    if let Some(s) = e.as_str() {
        return (String::new(), s.into());
    }
    // Gemini memberi kode 400 untuk kunci yang salah; alasan sebenarnya ada di rinciannya.
    let reason = e["details"].as_array().into_iter().flatten().map(|d| word(d, "reason")).find(|r| !r.is_empty());
    let code = reason.unwrap_or_else(|| word(e, "code"));
    (if code.is_empty() { word(e, "type") } else { code }, word(e, "message"))
}

fn classify(status: u32, code: &str) -> Fault {
    match (status, code) {
        (402, _) | (_, "payment_required" | "quota_exceeded" | "insufficient_quota" | "credit_balance_exhausted" | "402") => Fault::NoCredit,
        _ if code.ends_with("_limit_exceeded") && code != "rate_limit_exceeded" => Fault::NoCredit,
        (401, _) | (_, "authentication" | "401" | "API_KEY_INVALID" | "invalid_api_key") => Fault::BadKey,
        (403, _) | (_, "permission_denied" | "403") => Fault::Forbidden,
        (404, _) | (_, "model_not_found" | "404") => Fault::NoModel,
        (413, _) | (_, "context_length_exceeded") => Fault::TooLong,
        (429, _) | (_, "rate_limit_exceeded" | "too_many_requests" | "slow_down" | "429") => Fault::RateLimited,
        (408 | 504, _) => Fault::Timeout,
        (500.., _) | (_, "server_error" | "service_unavailable" | "api_error") => Fault::Overloaded,
        (_, "safety" | "recitation" | "prohibited_content" | "spii" | "blocklist" | "content_blocked" | "language") => Fault::Refused,
        _ => Fault::Unknown,
    }
}

/// Jawaban dengan status galat.
pub fn failure(p: ChatProvider, status: u32, body: &[u8]) -> Failure {
    let json: Value = serde_json::from_slice(body).unwrap_or_default();
    // Sebagian server membungkus galatnya dalam daftar satu isi.
    let root = json.as_array().and_then(|a| a.first()).unwrap_or(&json);
    let (code, detail) = error(root);
    let fault = match (p, status) {
        (Claude, 401) => Fault::BadKey,
        (Claude, 402) => Fault::NoCredit,
        (Claude, 403) => Fault::Forbidden,
        (Claude, 404) => Fault::NoModel,
        (Claude, 413) => Fault::TooLong,
        // Batas belanja bulanan juga datang sebagai 429, tetapi menunggu sebentar tidak menolong.
        (Claude, 429) if kind(&root["error"]["details"], "error_code") == "enforced_spend_limit_reached" => Fault::NoCredit,
        (Claude, 429) => Fault::RateLimited,
        (Claude, 504) => Fault::Timeout,
        (Claude, 500..) => Fault::Overloaded,
        (Claude, _) => Fault::Unknown,
        _ => classify(status, &code),
    };
    Failure { fault, detail }
}

// Daftar OpenAI hanya berisi nama, jadi model suara, gambar, dan sejenisnya disaring dari namanya.
const NOT_OPENAI: [&str; 9] = ["audio", "image", "realtime", "transcribe", "tts", "live", "search", "cyber", "instruct"];
const NOT_GEMINI: [&str; 10] = ["live", "tts", "image", "banana", "embedding", "robotics", "computer", "omni", "translate", "audio"];

fn openai_chat(id: &str) -> bool {
    let low = id.to_lowercase();
    !NOT_OPENAI.iter().any(|x| low.contains(x)) && (id.starts_with("gpt-") || id.starts_with("chat") || id.strip_prefix('o').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
}
fn router_chat(id: &str, m: &Value) -> bool {
    // Varian batch dan sejenisnya tidak bisa dipakai mengobrol.
    if id.is_empty() || id.contains(':') && !id.ends_with(":free") {
        return false;
    }
    id.starts_with("openrouter/auto") || m["architecture"]["output_modalities"].as_array().is_some_and(|all| all.iter().all(|o| o == "text"))
}

/// Model percakapan dari daftar penyedianya, dan kelanjutannya bila daftarnya bersambung.
pub fn read_models(p: ChatProvider, root: &Value) -> (Vec<Model>, Option<String>) {
    let list = |key: &str| root[key].as_array().cloned().unwrap_or_default();
    let named = |id: String, name: String| Model { name: if name.is_empty() { id.clone() } else { name }, id };
    let mut all: Vec<Model> = match p {
        Claude => list("data").iter().map(|m| named(word(m, "id"), word(m, "display_name"))).collect(),
        OpenAi | OpenRouter => {
            let mut data = list("data");
            data.sort_by_key(|m| Reverse(m["created"].as_i64().unwrap_or(0)));
            data.iter().map(|m| (word(m, "id"), m)).filter(|(id, m)| if p == OpenAi { openai_chat(id) } else { router_chat(id, m) }).map(|(id, m)| named(id, word(m, "name"))).collect()
        }
        Gemini => list("models").iter().map(|m| (word(m, "name").replace("models/", ""), m)).filter(|(id, _)| id.starts_with("gemini") && !NOT_GEMINI.iter().any(|x| id.contains(x))).map(|(id, m)| named(id, word(m, "displayName"))).collect(),
    };
    let mut seen = std::collections::HashSet::new();
    all.retain(|m| !m.id.is_empty() && seen.insert(m.id.clone()));
    let next = (p == Claude && root["has_more"] == true).then(|| word(root, "last_id")).filter(|id| !id.is_empty());
    (all, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "kunci-uji-123";

    fn asked(p: ChatProvider, model: &str) -> (Ask, Value) {
        let turns = [("Halo", true), ("Hai", false), ("Apa kabar?", true)].map(|(text, by_user)| Turn { by_user, text: text.into() });
        let a = question(p, KEY, model, "Jawab singkat.", &turns);
        let body = serde_json::from_slice(&a.body).unwrap();
        (a, body)
    }
    /// Seluruh teks jawaban dari aliran karangan, dipotong di sembarang tempat seperti di jaringan.
    fn answer(p: ChatProvider, stream: &str) -> Result<String, Failure> {
        let (mut events, mut all) = (Events::default(), String::new());
        for part in stream.as_bytes().chunks(7) {
            for data in events.push(part) {
                if let Ok(json) = serde_json::from_str::<Value>(&data) {
                    all.push_str(text(p, &json)?.unwrap_or_default());
                }
            }
        }
        Ok(all)
    }
    fn events(data: &[&str]) -> String {
        data.iter().map(|d| format!("event: x\ndata: {d}\n\n")).collect()
    }
    fn claude(stop: &str, texts: &[&str]) -> String {
        let mut all = vec![
            r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","model":"claude-opus-5-6","content":[],"stop_reason":null,"usage":{"input_tokens":10,"output_tokens":1}}}"#.to_owned(),
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#.into(),
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"rahasia"}}"#.into(),
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"abc"}}"#.into(),
            r#"{"type":"content_block_stop","index":0}"#.into(),
            r#"{"type":"ping"}"#.into(),
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"fallback","from":{"model":"a"},"to":{"model":"b"}}}"#.into(),
            r#"{"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}"#.into(),
        ];
        all.extend(texts.iter().map(|t| json!({"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":t}}).to_string()));
        all.push(json!({"type":"message_delta","delta":{"stop_reason":stop,"stop_sequence":null},"usage":{"output_tokens":12}}).to_string());
        all.push(r#"{"type":"message_stop"}"#.into());
        events(&all.iter().map(String::as_str).collect::<Vec<_>>())
    }

    #[test]
    fn claude_memakai_model_pengganti_dan_usaha_rendah() {
        let (a, body) = asked(Claude, "claude-opus-5-6");
        assert_eq!((a.method, a.host, a.path.as_str()), ("POST", "api.anthropic.com", "/v1/messages?beta=true"));
        assert!(a.headers.contains("anthropic-beta: server-side-fallback-2026-07-01\r\n") && a.headers.contains("anthropic-version: 2026-10-21\r\n"));
        assert!(a.headers.contains(KEY) && !a.path.contains(KEY));
        assert_eq!((&body["fallbacks"], &body["output_config"]["effort"], &body["stream"]), (&json!("default"), &json!("low"), &json!(true)));
        let roles: Vec<_> = body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["user", "assistant", "user"]);
        assert!(body.get("temperature").is_none());
        assert_eq!(answer(Claude, &claude("end_turn", &["Baik, ", "terima kasih é."])).unwrap(), "Baik, terima kasih é.");
    }

    #[test]
    fn claude_hanya_mengirim_yang_dikenal_modelnya() {
        for (model, effort, fallback) in [("claude-haiku-4-5", false, false), ("claude-sonnet-4-5", false, false), ("claude-haiku-5-5", true, false), ("claude-opus-4-8", true, false), ("claude-sonnet-5-6", true, true)] {
            let (a, body) = asked(Claude, model);
            assert_eq!((body.get("output_config").is_some(), body.get("fallbacks").is_some(), a.headers.contains("anthropic-beta")), (effort, fallback, fallback), "{model}");
        }
    }

    #[test]
    fn claude_memberi_tahu_sebab_berhentinya() {
        for (stop, fault) in [("refusal", Fault::Refused), ("max_tokens", Fault::CutOff)] {
            assert_eq!(answer(Claude, &claude(stop, &["Sebagian"])).unwrap_err().fault, fault);
        }
    }

    #[test]
    fn openai_dan_openrouter_memakai_bentuk_yang_sama() {
        for p in [OpenAi, OpenRouter] {
            let stream = format!(
                ": OPENROUTER PROCESSING\n\n{}data: [DONE]\n\n",
                events(&[
                    r#"{"type":"response.created","response":{"id":"r"}}"#,
                    r#"{"type":"response.reasoning_summary_text.delta","delta":"rahasia"}"#,
                    r#"{"type":"response.output_text.delta","delta":"Kabar "}"#,
                    r#"{"type":"response.output_text.delta","delta":"baik."}"#,
                    r#"{"type":"response.completed","response":{"id":"r"}}"#,
                ])
            );
            assert_eq!(answer(p, &stream).unwrap(), "Kabar baik.");
            let (a, body) = asked(p, "model-uji");
            assert!(a.path.ends_with("/v1/responses") && a.headers.contains(&format!("Authorization: Bearer {KEY}\r\n")));
            assert_eq!(body.get("store"), (p == OpenAi).then_some(&json!(false)));
            assert_eq!(body["instructions"], "Jawab singkat.");
            assert_eq!(body["input"][1]["role"], "assistant");
        }
        assert_eq!(asked(OpenRouter, "x").0.host, "openrouter.ai");
        assert_eq!(asked(OpenRouter, "x").0.path, "/api/v1/responses");
    }

    #[test]
    fn gemini_tidak_meninggalkan_percakapan_di_server() {
        let stream = events(&[
            r#"{"event_type":"interaction.created","interaction":{"id":"v1"}}"#,
            r#"{"event_type":"step.delta","index":0,"delta":{"type":"thought_summary","content":{"type":"text","text":"rahasia"}}}"#,
            r#"{"event_type":"step.delta","index":1,"delta":{"type":"text","text":"Baik "}}"#,
            r#"{"event_type":"step.delta","index":1,"delta":{"type":"text","text":"saja."}}"#,
            r#"{"event_type":"interaction.completed","interaction":{"id":"v1","status":"completed"}}"#,
            "[DONE]",
        ]);
        assert_eq!(answer(Gemini, &stream).unwrap(), "Baik saja.");
        let (a, body) = asked(Gemini, "gemini-helium");
        assert_eq!(a.path, "/v1beta/interactions?alt=sse");
        assert!(!a.path.contains(KEY) && a.headers.contains(&format!("x-goog-api-key: {KEY}\r\n")) && a.headers.contains("Api-Revision: 2026-05-20\r\n"));
        assert_eq!(body["store"], false);
        let types: Vec<_> = body["input"].as_array().unwrap().iter().map(|m| m["type"].as_str().unwrap()).collect();
        assert_eq!(types, ["user_input", "model_output", "user_input"]);
        assert_eq!(body["input"][2]["content"][0]["text"], "Apa kabar?");
    }

    // Isi galatnya dari dokumentasi resmi tiap penyedia, sama dengan yang dipakai tes versi C#.
    #[test]
    fn galat_dibedakan_menurut_sebabnya() {
        for (p, status, body, fault) in [
            (Claude, 401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"},"request_id":"r"}"#, Fault::BadKey),
            (Claude, 402, r#"{"type":"error","error":{"type":"billing_error","message":"x"}}"#, Fault::NoCredit),
            (Claude, 403, r#"{"type":"error","error":{"type":"permission_error","message":"x"}}"#, Fault::Forbidden),
            (Claude, 404, r#"{"type":"error","error":{"type":"not_found_error","message":"model: x"}}"#, Fault::NoModel),
            (Claude, 413, r#"{"type":"error","error":{"type":"request_too_large","message":"x"}}"#, Fault::TooLong),
            (Claude, 429, r#"{"type":"error","error":{"type":"rate_limit_error","message":"x"}}"#, Fault::RateLimited),
            (Claude, 429, r#"{"type":"error","error":{"type":"rate_limit_error","message":"x","details":{"error_code":"enforced_spend_limit_reached"}}}"#, Fault::NoCredit),
            (Claude, 529, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#, Fault::Overloaded),
            (Claude, 500, r#"{"type":"error","error":{"type":"api_error","message":"x"}}"#, Fault::Overloaded),
            (Claude, 504, r#"{"type":"error","error":{"type":"timeout_error","message":"x"}}"#, Fault::Timeout),
            (OpenAi, 401, r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error","param":null,"code":"invalid_api_key"}}"#, Fault::BadKey),
            (OpenAi, 429, r#"{"error":{"message":"x","type":"insufficient_quota","code":"credit_balance_exhausted"}}"#, Fault::NoCredit),
            (OpenAi, 429, r#"{"error":{"message":"x","type":"insufficient_quota","code":"project_spend_limit_exceeded"}}"#, Fault::NoCredit),
            (OpenAi, 429, r#"{"error":{"message":"x","type":"rate_limit_error","code":"slow_down"}}"#, Fault::RateLimited),
            (OpenAi, 404, r#"{"error":{"message":"x","type":"invalid_request_error","code":"model_not_found"}}"#, Fault::NoModel),
            (OpenAi, 503, "<html>sibuk</html>", Fault::Overloaded),
            (Gemini, 400, r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#, Fault::BadKey),
            (Gemini, 401, r#"[{"error":{"code":"authentication","message":"x"}}]"#, Fault::BadKey),
            (Gemini, 402, r#"{"error":{"code":"payment_required","message":"x"}}"#, Fault::NoCredit),
            (Gemini, 429, r#"{"error":{"code":"quota_exceeded","message":"x"}}"#, Fault::NoCredit),
            (Gemini, 429, r#"{"error":{"code":"rate_limit_exceeded","message":"x"}}"#, Fault::RateLimited),
            (Gemini, 400, r#"{"error":{"code":"invalid_request","message":"Nilai salah"}}"#, Fault::Unknown),
            (OpenRouter, 401, r#"{"error":{"message":"Missing Authentication header","code":401}}"#, Fault::BadKey),
            (OpenRouter, 402, r#"{"error":{"message":"x","code":402}}"#, Fault::NoCredit),
            (OpenRouter, 408, r#"{"error":{"message":"x","code":408}}"#, Fault::Timeout),
            (OpenRouter, 502, r#"{"error":{"message":"x","code":502}}"#, Fault::Overloaded),
        ] {
            let got = failure(p, status, body.as_bytes());
            assert_eq!(got.fault, fault, "{p:?} {status} {body}");
            if body.contains("Nilai salah") {
                assert_eq!(got.detail, "Nilai salah");
            }
        }
    }

    #[test]
    fn galat_di_tengah_jawaban() {
        for (p, data, fault) in [
            (Claude, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#, Fault::Overloaded),
            (OpenAi, r#"{"type":"error","code":"server_error","message":"x"}"#, Fault::Overloaded),
            (OpenRouter, r#"{"type":"response.failed","response":{"error":{"code":"rate_limit_exceeded","message":"x"}}}"#, Fault::RateLimited),
            (OpenAi, r#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}"#, Fault::CutOff),
            (OpenAi, r#"{"type":"response.refusal.delta","delta":"Maaf"}"#, Fault::Refused),
            (Gemini, r#"{"event_type":"error","error":{"code":"safety","message":"x"}}"#, Fault::Refused),
            (Gemini, r#"{"event_type":"error","error":{"code":"service_unavailable","message":"x"}}"#, Fault::Overloaded),
        ] {
            assert_eq!(answer(p, &events(&[data])).unwrap_err().fault, fault, "{data}");
        }
    }

    #[test]
    fn kejadian_berbaris_banyak_dan_akhir_baris_windows() {
        let mut e = Events::default();
        assert!(e.push(b"id: 1\r\ndata: satu\r\n").is_empty());
        assert_eq!(e.push(b"data:dua\r\n\r\n: komentar\n\ndata: tiga"), ["satu\ndua"]);
        assert_eq!(e.push(b"\n\n"), ["tiga"]);
    }

    #[test]
    fn daftar_hanya_berisi_model_percakapan() {
        let read = |p, text: &str| read_models(p, &serde_json::from_str(text).unwrap());
        let (all, next) = read(Claude, r#"{"data":[{"type":"model","id":"claude-opus-5-6","display_name":"Claude Opus 5.6","created_at":"2026-01-01T00:00:00Z"}],"has_more":true,"first_id":"a","last_id":"claude-opus-5-6"}"#);
        assert_eq!(all, [Model { id: "claude-opus-5-6".into(), name: "Claude Opus 5.6".into() }]);
        assert_eq!(models(Claude, KEY, next.as_deref()).path, "/v1/models?limit=1000&after_id=claude-opus-5-6");
        assert!(read(Claude, r#"{"data":[],"has_more":false,"last_id":"x"}"#).1.is_none());

        let ids = |p, text: &str| read(p, text).0.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(
            ids(OpenAi, r#"{"data":[{"id":"gpt-5.4","created":10},{"id":"gpt-6.2-sol","created":200},{"id":"gpt-image-2.6-flare","created":300},{"id":"text-embedding-3-large","created":5},{"id":"gpt-realtime-2.1","created":7},{"id":"o3","created":3}]}"#),
            ["gpt-6.2-sol", "gpt-5.4", "o3"]
        );
        assert_eq!(
            read(Gemini, r#"{"models":[{"name":"models/gemini-helium","displayName":"Gemini Helium"},{"name":"models/gemini-live-1"},{"name":"models/gemini-embedding-2"},{"name":"models/lyria-4"}]}"#).0,
            [Model { id: "gemini-helium".into(), name: "Gemini Helium".into() }]
        );
        assert_eq!(
            ids(OpenRouter, r#"{"data":[{"id":"openrouter/auto","name":"Auto Router","created":1,"architecture":{"output_modalities":["text","image"]}},{"id":"a/b","name":"B","created":3,"architecture":{"output_modalities":["text"]}},{"id":"a/b:batch","name":"B batch","created":4,"architecture":{"output_modalities":["text"]}},{"id":"a/c:free","name":"C gratis","created":2,"architecture":{"output_modalities":["text"]}},{"id":"a/gambar","name":"G","created":9,"architecture":{"output_modalities":["text","image"]}}]}"#),
            ["a/b", "a/c:free", "openrouter/auto"]
        );
        assert!(read(OpenAi, r#"{"object":"list"}"#).0.is_empty());
        assert_eq!(key_check(OpenRouter, KEY).unwrap().path, "/api/v1/key");
        assert!(key_check(Claude, KEY).is_none());
    }
}
