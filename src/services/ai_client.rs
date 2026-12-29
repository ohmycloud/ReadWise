//! OpenAI-compatible Chat Completions streaming SSE client built on `ureq` + OS thread
//! with incremental UTF-8/SSE frame decoding, `reasoning_content` detection, non-stream
//! JSON fallback, 60-second timeout, and instant cancellation.

use std::io::Read;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use tokio::sync::mpsc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiMessage {
    pub role: &'static str,
    pub content: String,
}

impl AiMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user",
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant",
            content: content.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AiRequest {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    pub system_prompt: Option<String>,
    pub messages: Vec<AiMessage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiStreamEvent {
    ReasoningStarted,
    Delta(String),
    Done,
    Error(String),
}

pub struct ActiveAiStream {
    cancel: Arc<AtomicBool>,
}

impl ActiveAiStream {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// Start a streaming Chat Completions request on a dedicated OS thread.
/// Events arrive through the returned Tokio unbounded receiver.
pub fn start_stream(
    req: AiRequest,
) -> (ActiveAiStream, mpsc::UnboundedReceiver<AiStreamEvent>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::unbounded_channel();
    let cancel_flag = cancel.clone();

    std::thread::Builder::new()
        .name("readwise-ai-stream".into())
        .spawn(move || {
            run_stream_blocking(req, cancel_flag, tx);
        })
        .ok();

    (ActiveAiStream { cancel }, rx)
}

fn run_stream_blocking(
    req: AiRequest,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<AiStreamEvent>,
) {
    let mut messages = Vec::with_capacity(req.messages.len() + 1);
    if let Some(sys) = req
        .system_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        messages.push(serde_json::json!({
            "role": "system",
            "content": sys,
        }));
    }
    for m in &req.messages {
        messages.push(serde_json::json!({
            "role": m.role,
            "content": m.content,
        }));
    }

    let payload = serde_json::json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
    });

    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::new_with_config(config);

    let mut request = agent
        .post(&req.endpoint)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    let key = req.api_key.trim();
    if !key.is_empty() {
        request = request.header("Authorization", &format!("Bearer {key}"));
    }

    let response = match request.send(payload.to_string().as_bytes()) {
        Ok(resp) => resp,
        Err(err) => {
            if !cancel.load(Ordering::Acquire) {
                let _ = tx.send(AiStreamEvent::Error(format!("AI 请求失败：{err}")));
            }
            return;
        }
    };

    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if status >= 400 {
        let mut body_text = String::new();
        let _ = response
            .into_body()
            .into_reader()
            .take(16 * 1024)
            .read_to_string(&mut body_text);
        let msg = extract_error_message(&body_text)
            .unwrap_or_else(|| format!("HTTP {status}: {}", body_text.trim()));
        if !cancel.load(Ordering::Acquire) {
            let _ = tx.send(AiStreamEvent::Error(msg));
        }
        return;
    }

    // Non-streaming JSON fallback (some OpenAI-compatible servers ignore `stream: true`).
    if content_type.contains("application/json") && !content_type.contains("event-stream") {
        let mut body_text = String::new();
        if let Err(err) = response.into_body().into_reader().read_to_string(&mut body_text) {
            if !cancel.load(Ordering::Acquire) {
                let _ = tx.send(AiStreamEvent::Error(format!("读取 AI 响应失败：{err}")));
            }
            return;
        }
        if cancel.load(Ordering::Acquire) {
            return;
        }
        if let Some(content) = extract_non_stream_content(&body_text) {
            let _ = tx.send(AiStreamEvent::Delta(content));
            let _ = tx.send(AiStreamEvent::Done);
        } else if let Some(err_msg) = extract_error_message(&body_text) {
            let _ = tx.send(AiStreamEvent::Error(err_msg));
        } else {
            let _ = tx.send(AiStreamEvent::Error("AI 未返回有效内容".to_string()));
        }
        return;
    }

    let mut reader = response.into_body().into_reader();
    let mut decoder = AiSseDecoder::default();
    let mut buf = [0u8; 4096];
    let mut done_sent = false;

    loop {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                for ev in decoder.push(&buf[..n]) {
                    if matches!(ev, AiStreamEvent::Done) {
                        done_sent = true;
                    }
                    let is_err = matches!(ev, AiStreamEvent::Error(_));
                    let _ = tx.send(ev);
                    if done_sent || is_err {
                        return;
                    }
                }
            }
            Err(err) => {
                if !cancel.load(Ordering::Acquire) {
                    let _ = tx.send(AiStreamEvent::Error(format!("读取流式响应中断：{err}")));
                }
                return;
            }
        }
    }

    if !done_sent && !cancel.load(Ordering::Acquire) {
        // Flush trailing data if server closed connection without final blank line.
        if !decoder.pending.is_empty() {
            for ev in decoder.push(b"\n\n") {
                if matches!(ev, AiStreamEvent::Done) {
                    done_sent = true;
                }
                let _ = tx.send(ev);
            }
        }
        if !done_sent {
            let _ = tx.send(AiStreamEvent::Done);
        }
    }
}

#[derive(Default)]
pub struct AiSseDecoder {
    pub pending: Vec<u8>,
    pub saw_reasoning: bool,
    pub saw_content: bool,
}

impl AiSseDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<AiStreamEvent> {
        self.pending.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some((frame_end, delim_len)) = sse_frame_boundary(&self.pending) {
            let mut frame_bytes: Vec<u8> = self.pending.drain(..frame_end + delim_len).collect();
            frame_bytes.truncate(frame_end);
            let Ok(frame) = String::from_utf8(frame_bytes) else {
                out.push(AiStreamEvent::Error("AI 返回了无效的 UTF-8 流数据".into()));
                continue;
            };
            let payload = frame
                .lines()
                .filter_map(|line| line.trim_end_matches('\r').strip_prefix("data:"))
                .map(|d| d.strip_prefix(' ').unwrap_or(d))
                .collect::<Vec<_>>()
                .join("\n");
            if payload.is_empty() {
                continue;
            }
            if payload.trim() == "[DONE]" {
                out.push(AiStreamEvent::Done);
                continue;
            }
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&payload) else {
                continue;
            };
            if let Some(err) = json
                .get("error")
                .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
            {
                out.push(AiStreamEvent::Error(err.to_string()));
                continue;
            }
            let delta = json
                .get("choices")
                .and_then(|c| c.as_array())
                .and_then(|arr| arr.first())
                .and_then(|first| first.get("delta").or_else(|| first.get("message")));
            if let Some(delta) = delta {
                if let Some(content) = delta.get("content").and_then(|c| c.as_str())
                    && !content.is_empty()
                {
                    self.saw_content = true;
                    out.push(AiStreamEvent::Delta(content.to_string()));
                } else if !self.saw_content
                    && !self.saw_reasoning
                    && delta
                        .get("reasoning_content")
                        .and_then(|r| r.as_str())
                        .is_some_and(|r| !r.is_empty())
                {
                    self.saw_reasoning = true;
                    out.push(AiStreamEvent::ReasoningStarted);
                }
            }
        }
        out
    }
}

fn sse_frame_boundary(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\n' && bytes[i + 1] == b'\n' {
            return Some((i, 2));
        }
        if i + 3 < bytes.len()
            && bytes[i] == b'\r'
            && bytes[i + 1] == b'\n'
            && bytes[i + 2] == b'\r'
            && bytes[i + 3] == b'\n'
        {
            return Some((i, 4));
        }
        i += 1;
    }
    None
}

fn extract_non_stream_content(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = json
        .get("choices")?
        .as_array()?
        .first()?
        .get("message")?
        .get("content")?
        .as_str()?;
    (!text.is_empty()).then(|| text.to_string())
}

fn extract_error_message(body: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    json.get("error")
        .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_split_sse_frames_with_reasoning_and_content() {
        let mut dec = AiSseDecoder::default();
        let chunk1 = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hmm\"}}]}\n\ndata: {\"choices\":[{\"del";
        let chunk2 = b"ta\":{\"content\":\"Hello\"}}]}\n\ndata: [DONE]\n\n";
        let ev1 = dec.push(chunk1);
        assert_eq!(ev1, vec![AiStreamEvent::ReasoningStarted]);
        let ev2 = dec.push(chunk2);
        assert_eq!(
            ev2,
            vec![AiStreamEvent::Delta("Hello".into()), AiStreamEvent::Done]
        );
    }
}
