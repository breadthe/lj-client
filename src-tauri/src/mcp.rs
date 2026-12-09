//! A small client for the LaraJobs MCP server (Streamable HTTP, JSON-RPC over POST).
//!
//! Each poll opens a session (`initialize` and `notifications/initialized`, which LaraJobs
//! doesn't count against the hourly allowance), then makes `tools/call` requests, which it does.

use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};

pub const MCP_URL: &str = "https://larajobs.com/mcp";
const PROTOCOL_VERSION: &str = "2025-06-18";
/// When a 429 arrives without a usable `Retry-After`, the allowance window is an hour.
const DEFAULT_RETRY_SECONDS: u64 = 3600;

pub struct Session {
    http: Client,
    url: String,
    token: String,
    session_id: Option<String>,
    protocol: String,
    next_id: u64,
}

struct Reply {
    status: StatusCode,
    session_id: Option<String>,
    content_type: String,
    body: String,
}

impl Session {
    pub async fn open(http: &Client, token: &str) -> AppResult<Session> {
        Session::open_at(http, MCP_URL, token).await
    }

    pub async fn open_at(http: &Client, url: &str, token: &str) -> AppResult<Session> {
        let mut session = Session {
            http: http.clone(),
            url: url.to_string(),
            token: token.to_string(),
            session_id: None,
            protocol: PROTOCOL_VERSION.to_string(),
            next_id: 1,
        };
        let id = session.take_id();
        let init = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "larajobs-client", "version": env!("CARGO_PKG_VERSION") }
            }
        });
        let reply = session.post(&init).await?;
        let message = parse_rpc(&reply.content_type, &reply.body, id)?;
        let result = rpc_result(&message)?;
        if let Some(version) = result["protocolVersion"].as_str() {
            session.protocol = version.to_string();
        }
        session.session_id = reply.session_id;
        // A notification has no answer; some servers reply 202, some 200. Either is fine.
        let _ = session
            .post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await?;
        Ok(session)
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    async fn post(&self, body: &Value) -> AppResult<Reply> {
        let mut request = self
            .http
            .post(&self.url)
            .bearer_auth(&self.token)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header("MCP-Protocol-Version", &self.protocol)
            .json(body);
        if let Some(id) = &self.session_id {
            request = request.header("Mcp-Session-Id", id);
        }
        let response = request.send().await?;
        let status = response.status();
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let session_id = response
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let text = response.text().await?;

        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(AppError::RateLimited(
                retry_after.unwrap_or(DEFAULT_RETRY_SECONDS),
            ));
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(AppError::Unauthorized);
        }
        if !status.is_success() {
            let snippet: String = text.chars().take(200).collect();
            return Err(AppError::Server(format!(
                "HTTP {} {}",
                status.as_u16(),
                snippet
            )));
        }
        Ok(Reply {
            status,
            session_id,
            content_type,
            body: text,
        })
    }

    /// Calls a tool and returns its structured result (the page object for `search_jobs`).
    pub async fn call_tool(&mut self, name: &str, arguments: Value) -> AppResult<Value> {
        let id = self.take_id();
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        });
        let reply = self.post(&request).await?;
        debug_assert!(reply.status.is_success());
        let message = parse_rpc(&reply.content_type, &reply.body, id)?;
        tool_payload(rpc_result(&message)?)
    }
}

/// Finds the JSON-RPC message with `id` in a reply that is either plain JSON or a server-sent
/// event stream (`data:` lines, each holding one message).
pub fn parse_rpc(content_type: &str, body: &str, id: u64) -> AppResult<Value> {
    if content_type.contains("text/event-stream") {
        let mut last: Option<Value> = None;
        for line in body.lines() {
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(data.trim()) else {
                continue;
            };
            if value["id"].as_u64() == Some(id) {
                return Ok(value);
            }
            last = Some(value);
        }
        return last.ok_or_else(|| AppError::Server("empty event stream".into()));
    }
    let value: Value = serde_json::from_str(body)?;
    // A batch reply is an array; this client never sends batches, but be forgiving.
    if let Some(items) = value.as_array() {
        return items
            .iter()
            .find(|v| v["id"].as_u64() == Some(id))
            .cloned()
            .ok_or_else(|| AppError::Server("no reply for the request".into()));
    }
    Ok(value)
}

/// The `result` of a JSON-RPC message, or its error as a message.
pub fn rpc_result(message: &Value) -> AppResult<&Value> {
    if let Some(error) = message.get("error") {
        let text = error["message"].as_str().unwrap_or("unknown error");
        return Err(AppError::Server(text.to_string()));
    }
    message
        .get("result")
        .ok_or_else(|| AppError::Server("reply has no result".into()))
}

/// What a tool call returned: `structuredContent` when there is any, otherwise the first text
/// block parsed as JSON. A tool-level error becomes an error.
pub fn tool_payload(result: &Value) -> AppResult<Value> {
    let text_of = |result: &Value| -> String {
        result["content"]
            .as_array()
            .and_then(|items| items.iter().find_map(|c| c["text"].as_str()))
            .unwrap_or("")
            .to_string()
    };
    if result["isError"].as_bool() == Some(true) {
        let text = text_of(result);
        let snippet: String = text.chars().take(300).collect();
        return Err(AppError::Server(if snippet.is_empty() {
            "the tool reported an error".into()
        } else {
            snippet
        }));
    }
    if let Some(structured) = result.get("structuredContent")
        && !structured.is_null()
    {
        return Ok(structured.clone());
    }
    let text = text_of(result);
    if text.is_empty() {
        return Err(AppError::Server("the tool returned nothing".into()));
    }
    Ok(serde_json::from_str(&text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_json_replies() {
        let body = r#"{"jsonrpc":"2.0","id":2,"result":{"structuredContent":{"jobs":[],"next_cursor":null}}}"#;
        let message = parse_rpc("application/json", body, 2).unwrap();
        let payload = tool_payload(rpc_result(&message).unwrap()).unwrap();
        assert_eq!(payload["jobs"], json!([]));
    }

    #[test]
    fn reads_event_stream_replies() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"ok\":true}}\n\n";
        let message = parse_rpc("text/event-stream", body, 7).unwrap();
        assert_eq!(rpc_result(&message).unwrap()["ok"], json!(true));
    }

    #[test]
    fn falls_back_to_the_text_block() {
        let result =
            json!({ "content": [{ "type": "text", "text": "{\"jobs\":[{\"id\":\"a\"}]}" }] });
        let payload = tool_payload(&result).unwrap();
        assert_eq!(payload["jobs"][0]["id"], json!("a"));
    }

    #[test]
    fn tool_errors_become_errors() {
        let result =
            json!({ "isError": true, "content": [{ "type": "text", "text": "Invalid cursor" }] });
        let err = tool_payload(&result).unwrap_err();
        assert!(err.to_string().contains("Invalid cursor"));
    }

    #[test]
    fn rpc_errors_become_errors() {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32602, "message": "bad params" } });
        assert!(
            rpc_result(&message)
                .unwrap_err()
                .to_string()
                .contains("bad params")
        );
    }
}
