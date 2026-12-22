//! Direct Responses stream. Conversation context is scoped to the current
//! on-device chat. A suggested action never executes in the network thread.
use super::{auth, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use violet::http;

pub enum Reply {
    Text(String),
    Open(String),
}
const NETWORK: &str = "Can’t reach OpenAI. Check your connection.";
const INTERRUPTED: &str = "Reply interrupted. Tap Retry to send again.";

fn status(n: u16) -> Result<()> {
    match n {
        200 => Ok(()),
        401 => Err("Session expired. Sign out and reconnect."),
        403 => Err("Check plan access in ChatGPT settings."),
        429 => Err("ChatGPT usage limit reached. Try again later."),
        400..=499 => Err("OpenAI couldn’t accept this request."),
        _ => Err(NETWORK),
    }
}
fn model(catalog: &Value) -> Result<&str> {
    catalog["models"]
        .as_array()
        .and_then(|list| list.iter().find(|m| m["visibility"] == "list"))
        .and_then(|m| m["slug"].as_str())
        .filter(|s| !s.is_empty())
        .ok_or("No chat models available for this account.")
}
fn request(model: &str, lines: &[(bool, String)]) -> Value {
    let input: Vec<_> = lines
        .iter()
        .map(|(user, line)| json!({"role":if *user {"user"}else{"assistant"},"content":line}))
        .collect();
    let mut v = json!({"model":model,"store":false,"stream":true,"input":input,
        "instructions":"You are Violet, a concise text assistant on a Violet phone. You can suggest opening an app when explicitly asked. The phone asks the user first. Never claim a device action has succeeded. You cannot use a Mac, build apps or access personal files."});
    // Keep ordinary text conversations independent of tool availability.
    if lines.last().is_some_and(|(_, s)| {
        s.split_whitespace()
            .any(|w| w.eq_ignore_ascii_case("open") || w.eq_ignore_ascii_case("launch"))
    }) {
        v["tools"] = json!([{"type":"namespace","name":"violet","description":"Request a phone action with user approval.",
            "tools":[{"type":"function","name":"open_app","description":"Suggest opening an app by its visible name.",
            "strict":true,"parameters":{"type":"object","properties":{"app":{"type":"string"}},"required":["app"],"additionalProperties":false}}]}]);
    }
    v
}
fn completed(response: &Value, partial: String) -> Result<Reply> {
    if response["status"] != "completed" {
        return Err(INTERRUPTED);
    }
    let mut text = String::new();
    let mut action = None;
    for item in response["output"].as_array().ok_or(INTERRUPTED)? {
        match item["type"].as_str() {
            Some("function_call")
                if item["name"] == "open_app"
                    && action.is_none()
                    && (item["namespace"].is_null() || item["namespace"] == "violet") =>
            {
                let args: Value =
                    serde_json::from_str(item["arguments"].as_str().ok_or(INTERRUPTED)?)
                        .map_err(|_| INTERRUPTED)?;
                action = Some(auth::field(&args, "app")?.to_string());
            }
            Some("function_call") => return Err("Unsupported phone action."),
            Some("message") => {
                for part in item["content"].as_array().ok_or(INTERRUPTED)? {
                    if let Some(s) = part["text"].as_str().or_else(|| part["refusal"].as_str()) {
                        text.push_str(s);
                    }
                }
            }
            _ => (),
        }
    }
    if let Some(name) = action {
        return Ok(Reply::Open(name));
    }
    if text.is_empty() {
        text = partial;
    }
    if text.is_empty() || text.len() > 65536 {
        return Err("No usable text reply. Try a shorter question.");
    }
    Ok(Reply::Text(text))
}
fn stream(r: impl Read, mut delta: impl FnMut(&str)) -> Result<Reply> {
    let mut lines = BufReader::new(r.take(8 * 1024 * 1024)).lines();
    let mut data = String::new();
    let mut partial = String::new();
    loop {
        let line = lines.next().ok_or(INTERRUPTED)?.map_err(|_| INTERRUPTED)?;
        if let Some(value) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value.trim_start());
            if data.len() > 1024 * 1024 {
                return Err(INTERRUPTED);
            }
        } else if line.is_empty() && !data.is_empty() {
            let ev: Value = serde_json::from_str(&data).map_err(|_| INTERRUPTED)?;
            data.clear();
            match ev["type"].as_str() {
                Some("response.output_text.delta") => {
                    let s = ev["delta"].as_str().ok_or(INTERRUPTED)?;
                    if partial.len() + s.len() > 65536 {
                        return Err("Reply too long. Ask for a shorter answer.");
                    }
                    partial.push_str(s);
                    delta(s);
                }
                Some("response.completed") => return completed(&ev["response"], partial),
                Some("response.failed" | "response.incomplete" | "error") => {
                    return Err(INTERRUPTED)
                }
                _ => (),
            }
        }
    }
}
pub fn ask(
    lines: &[(bool, String)],
    cached: &mut Option<String>,
    delta: impl FnMut(&str),
) -> Result<Reply> {
    let token = auth::access()?;
    let bearer = format!("Bearer {token}");
    let header = ("Authorization", bearer.as_str());
    if cached.is_none() {
        let r = http::request_with_limit(
            "GET",
            "https://api.openai.com/v1/models",
            &[header],
            &[],
            4 << 20,
        )
        .map_err(|_| NETWORK)?;
        status(r.status)?;
        let catalog = serde_json::from_slice(&r.body).map_err(|_| NETWORK)?;
        *cached = Some(model(&catalog)?.to_owned());
    }
    let body = request(cached.as_deref().ok_or(NETWORK)?, lines);
    let (code, reader) = http::post_stream(
        "https://api.openai.com/v1/responses",
        &[
            header,
            ("Content-Type", "application/json"),
            ("Accept", "text/event-stream"),
        ],
        body.to_string().as_bytes(),
    )
    .map_err(|_| NETWORK)?;
    if code != 200 {
        *cached = None;
    }
    status(code)?;
    stream(reader, delta)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_completion_required() {
        let d="event: response.output_text.delta\r\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Hi\"}\r\n\r\n";
        assert!(stream(d.as_bytes(), |_| {}).is_err());
        let s=format!("{d}data: {{\"type\":\"response.completed\",\"response\":{{\"status\":\"completed\",\"output\":[]}}}}\n\n");
        let mut out = String::new();
        assert!(matches!(stream(s.as_bytes(),|v|out.push_str(v)),Ok(Reply::Text(t)) if t=="Hi"));
        assert_eq!(out, "Hi");
        assert!(stream(
            b"data: {\"type\":\"response.failed\"}\n\n".as_slice(),
            |_| {}
        )
        .is_err());
    }
    #[test]
    fn only_offer_actions_explicitly_requested() {
        let lines = vec![
            (true, "Hello".to_owned()),
            (false, "Hi".to_owned()),
            (true, "Next".to_owned()),
        ];
        let r = request("test", &lines);
        assert_eq!(r["input"][1]["role"], "assistant");
        assert_eq!(r["store"], false);
        assert_eq!(r["stream"], true);
        assert!(r.get("tools").is_none());
        let r = request("test", &[(true, String::from("Open Settings"))]);
        assert_eq!(r["tools"][0]["type"], "namespace");
        assert_eq!(model(&json!({"models":[{"slug":"no","visibility":"hidden"},{"slug":"ok","visibility":"list"}]})).unwrap(),"ok");
        let bad = json!({"status":"completed","output":[{"type":"function_call","name":"shell"}]});
        assert!(completed(&bad, String::new()).is_err());
    }
}
