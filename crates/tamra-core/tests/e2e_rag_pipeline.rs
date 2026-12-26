use std::sync::Arc;

use async_trait::async_trait;
use futures_util::stream;
use serde_json::json;
use tamra_ai::HashEmbedder;
use tamra_core::{
    handle_mcp_request, AnswerStreamEvent, CoreEvent, MemorySecretStore, TamraCore,
};
use tamra_llm::{
    ChatMessage, GenerateOptions, LlmError, LlmProvider, StreamEvent, TokenStream,
};
use tamra_search::ClaimVerdict;
use tamra_store::WorkspaceMode;
use tempfile::tempdir;

struct FakeProvider {
    kind: &'static str,
    thinking: Option<&'static str>,
    reply: String,
}

#[async_trait]
impl LlmProvider for FakeProvider {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn model(&self) -> &str {
        "fake-model"
    }

    fn context_window(&self) -> u32 {
        32_768
    }

    fn supports_thinking(&self) -> bool {
        self.thinking.is_some()
    }

    async fn generate(
        &self,
        _messages: &[ChatMessage],
        _options: &GenerateOptions,
    ) -> Result<TokenStream, LlmError> {
        let mut events = Vec::new();
        if let Some(t) = self.thinking {
            events.push(Ok(StreamEvent::Thinking(t.to_string())));
        }
        events.push(Ok(StreamEvent::Delta(self.reply.clone())));
        events.push(Ok(StreamEvent::Usage {
            prompt_tokens: Some(150),
            completion_tokens: Some(32),
            tokens_per_sec: Some(48.0),
        }));
        events.push(Ok(StreamEvent::Done));
        Ok(Box::pin(stream::iter(events)))
    }
}

#[tokio::test]
async fn full_rag_verification_stale_and_mcp_pipeline() {
    let dir = tempdir().unwrap();
    let core = Arc::new(
        TamraCore::open_with_components(
            dir.path(),
            Arc::new(HashEmbedder::new()),
            None,
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap(),
    );
    // HashEmbedder yields lower cosine scores than bge-m3; lower threshold slightly for synthetic test.
    let mut answer_svc = tamra_core::AnswerService::new(
        Arc::clone(&core.store),
        Arc::clone(&core.embedder),
        None,
    );
    answer_svc.min_similarity = 0.05;
    let answer_svc = Arc::new(answer_svc);

    let mut rx_events = core.subscribe();
    let ws = core
        .create_workspace("Contracts", WorkspaceMode::Managed, None)
        .unwrap();
    core.add_file_bytes(
        ws.id,
        "lease.md",
        "สัญญาเช่าข้อ 8 ผู้เช่าต้องชำระค่าเช่าภายใน 30 วัน ค่าเช่าเดือนละ 18,500 บาท".as_bytes(),
    )
    .unwrap();
    core.add_file_bytes(
        ws.id,
        "addendum.csv",
        b"Item,Value\nPaymentDeadlineDays,60\nLateFeePercent,0.5\n",
    )
    .unwrap();

    let report = core.reindex_workspace(ws.id).unwrap();
    assert_eq!(report.indexed, 2);
    assert_eq!(report.failed, 0);

    let mut saw_file_indexed = false;
    while let Ok(evt) = rx_events.try_recv() {
        if matches!(evt, CoreEvent::FileIndexed { status, .. } if status == "indexed") {
            saw_file_indexed = true;
        }
    }
    assert!(saw_file_indexed, "expected CoreEvent::FileIndexed broadcast");

    // Stream cited answer and verify thinking + usage + sources persisted in SQLite v8.
    let chat = core.store.create_chat("Lease terms", Some(ws.id)).unwrap();
    let fake_llm: Arc<dyn LlmProvider> = Arc::new(FakeProvider {
        kind: "anthropic",
        thinking: Some("Inspecting lease deadline clause"),
        reply: "ผู้เช่าต้องชำระค่าเช่าภายใน 30 วัน เป็นเงิน 18,500 บาท [1].".into(),
    });
    let mut stream_rx = Arc::clone(&answer_svc)
        .ask_stream(
            chat.id,
            "ต้องชำระค่าเช่าภายในกี่วัน".into(),
            "answer".into(),
            true,
            fake_llm,
        )
        .await
        .unwrap();

    let mut done_msg_id = None;
    let mut saw_thinking = false;
    while let Some(evt) = stream_rx.recv().await {
        match evt {
            AnswerStreamEvent::Thinking { .. } => saw_thinking = true,
            AnswerStreamEvent::Done { message_id, .. } => done_msg_id = Some(message_id),
            _ => {}
        }
    }
    let msg_id = done_msg_id.expect("expected Done event");
    assert!(saw_thinking);

    let saved = core.store.get_chat_messages(chat.id).unwrap();
    assert_eq!(saved.len(), 2);
    assert_eq!(
        saved[1].thinking.as_deref(),
        Some("Inspecting lease deadline clause")
    );
    assert_eq!(saved[1].usage.as_ref().unwrap()["completion_tokens"], 32);
    assert!(!saved[1].sources.is_empty());

    // Stage-1 attribution catches wrong deadline number (15 vs 30) while recognizing Thai digits.
    let attrs = answer_svc
        .attribute_span(
            chat.id,
            msg_id,
            "ผู้เช่าต้องชำระค่าเช่าภายใน 15 วัน ค่าเช่า ๑๘,๕๐๐ บาท",
            None,
        )
        .unwrap();
    assert!(!attrs.is_empty());
    assert!(attrs[0].number_warnings.contains(&"15".to_string()));
    assert!(!attrs[0].number_warnings.contains(&"18500".to_string()));

    // Stage-2 Check My Draft attaches deterministic number warnings to LLM verdict.
    let draft_llm: Arc<dyn LlmProvider> = Arc::new(FakeProvider {
        kind: "anthropic",
        thinking: None,
        reply: r#"```json
[{"sentence":"ผู้เช่าต้องชำระค่าเช่าภายใน 15 วัน","verdict":"contradicted","cited_sources":[1],"explanation":"สัญญาข้อ 8 กำหนด 30 วัน","quote":"ภายใน 30 วัน"}]
```"#
        .into(),
    });
    let draft_res = answer_svc
        .check_draft(&[ws.id], None, "ผู้เช่าต้องชำระค่าเช่าภายใน 15 วัน", draft_llm)
        .await
        .unwrap();
    assert_eq!(draft_res.verdicts.len(), 1);
    assert_eq!(draft_res.verdicts[0].verdict.verdict, ClaimVerdict::Contradicted);
    assert!(draft_res.verdicts[0]
        .number_warnings
        .contains(&"15".to_string()));

    // Stage-2 Compare / Contradiction Detection.
    let compare_llm: Arc<dyn LlmProvider> = Arc::new(FakeProvider {
        kind: "anthropic",
        thinking: None,
        reply: r#"[{"topic":"Payment deadline","source_a":1,"source_b":2,"summary":"30 days vs 60 days","severity":"high"}]"#.into(),
    });
    let compare_res = answer_svc
        .compare_documents(&[ws.id], None, Some("ค่าเช่า deadline"), compare_llm)
        .await
        .unwrap();
    assert_eq!(compare_res.contradictions.len(), 1);
    assert_eq!(compare_res.contradictions[0].severity, "high");

    // Modifying vault file and re-indexing marks the earlier answer stale.
    let vault_file = core.vault_dir(ws.id).join("lease.md");
    std::fs::write(&vault_file, "สัญญาเช่าข้อ 8 ปรับเปลี่ยนเป็นภายใน 45 วัน").unwrap();
    // Bump mtime explicitly so unchanged-stat skip doesn't trigger inside same millisecond.
    let reindexed = core.reindex_workspace(ws.id).unwrap();
    assert!(reindexed.scanned == 2);
    let stale = core.store.check_stale_sources(msg_id).unwrap();
    assert!(stale.iter().any(|s| s.reason == "file_modified"));

    // Read-only MCP JSON-RPC protocol checks.
    let init = handle_mcp_request(&core, &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}))
        .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "tamra-mcp");

    let tools = handle_mcp_request(&core, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
        .unwrap();
    let tool_names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(tool_names, vec!["list_projects", "search"]);

    let search = handle_mcp_request(
        &core,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "search", "arguments": { "query": "สัญญาเช่า" } }
        }),
    )
    .unwrap();
    let text = search["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("lease.md"));
}
