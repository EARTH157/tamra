//! LLM provider abstractions, cloud presets, mirrored model catalog, hardware guards,
//! resumable multi-mirror downloader, `llama-server` supervisor, and idle memory eviction.

pub mod anthropic;
pub mod catalog;
pub mod downloader;
pub mod gemini;
pub mod llama;
pub mod memory;
pub mod openai;
pub mod presets;
pub mod provider;

pub use anthropic::AnthropicProvider;
pub use catalog::{
    bundled_catalog, recommend_tier, should_offload_gpu, GpuDevice, HardwareProfile, ModelCatalog,
    ModelEntry, ModelFile, ModelRole,
};
pub use downloader::{download_model_file, DownloadError, DownloadProgress};
pub use gemini::GeminiProvider;
pub use llama::{
    parse_llama_devices, read_gguf_metadata, GgufMetadata, LlamaServerConfig,
    LlamaServerSupervisor,
};
pub use memory::{MemoryBudget, MemoryManager, MemorySlot};
pub use openai::OpenAiCompatProvider;
pub use presets::{cloud_presets, find_preset, PresetModel, ProviderKind, ProviderPreset};
pub use provider::{
    ChatMessage, GenerateOptions, LlmError, LlmProvider, MessageRole, StreamEvent, TokenStream,
};
