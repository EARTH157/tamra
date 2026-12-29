//! Read-only stdio JSON-RPC 2.0 MCP server exposing `list_projects` and `search`.

use std::io::{self, BufRead, Write};

use serde_json::{json, Value};
use tamra_search::{fts_query, MAX_FTS_TERMS};

use crate::core::TamraCore;

/// Process one JSON-RPC 2.0 MCP request directly against `TamraCore`.
/// Returns `None` for notifications (requests without `id`).
pub fn handle_mcp_request(core: &TamraCore, raw: &Value) -> Option<Value> {
    let id = raw.get("id")?.clone();
    let method = raw.get("method").and_then(Value::as_str).unwrap_or("");
    let params = raw.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "tamra-mcp",
                "version": env!("CARGO_PKG_VERSION"),
            }
        })),
        "tools/list" => Ok(json!({
            "tools": [
                {
                    "name": "list_projects",
                    "description": "List all Tamra document workspaces and their indexing counts (read-only).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                    }
                },
                {
                    "name": "search",
                    "description": "Search indexed documents across Tamra workspaces using TH/EN/ZH trigram search (read-only).",
                    "inputSchema": {
                        "type": "object",
                        "required": ["query"],
                        "properties": {
                            "query": { "type": "string" },
                            "project_ids": {
                                "type": "array",
                                "items": { "type": "integer" }
                            },
                            "limit": { "type": "integer", "minimum": 1, "maximum": 30 }
                        }
                    }
                }
            ]
        })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match name {
                "list_projects" => match core.list_workspaces() {
                    Ok(ws) => Ok(json!({
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&ws).unwrap_or_default() }]
                    })),
                    Err(e) => Err((-32000, e.to_string())),
                },
                "search" => {
                    let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                    let limit = args
                        .get("limit")
                        .and_then(Value::as_u64)
                        .map(|n| n.clamp(1, 30) as usize)
                        .unwrap_or(8);
                    let col_ids = args
                        .get("project_ids")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_i64).collect::<Vec<_>>())
                        .or_else(|| {
                            core.store
                                .list_collections()
                                .ok()
                                .map(|cols| cols.into_iter().map(|c| c.id).collect())
                        })
                        .unwrap_or_default();
                    let Some(expr) = fts_query(query, MAX_FTS_TERMS) else {
                        return Some(json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": { "content": [{ "type": "text", "text": "[]" }] }
                        }));
                    };
                    match core.store.search_keyword(&col_ids, None, &expr, limit) {
                        Ok(ids) => match core.store.get_chunks(&ids) {
                            Ok(chunks) => Ok(json!({
                                "content": [{ "type": "text", "text": serde_json::to_string_pretty(&chunks).unwrap_or_default() }]
                            })),
                            Err(e) => Err((-32000, e.to_string())),
                        },
                        Err(e) => Err((-32000, e.to_string())),
                    }
                }
                _ => Err((-32601, format!("unknown tool: {name}"))),
            }
        }
        "ping" => Ok(json!({})),
        _ => Err((-32601, format!("method not found: {method}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": msg }
        }),
    })
}

/// Run the read-only stdio JSON-RPC MCP server loop until EOF.
pub fn run_stdio_mcp(core: &TamraCore) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(resp) = handle_mcp_request(core, &req) {
            let encoded = serde_json::to_string(&resp).unwrap_or_default();
            writeln!(stdout, "{encoded}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
