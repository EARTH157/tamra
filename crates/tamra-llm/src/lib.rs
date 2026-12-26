//! LLM provider abstractions, cloud presets, mirrored model catalog, hardware guards,
//! and idle memory eviction for Tamra 2.0.

pub mod anthropic;
pub mod catalog;
pub mod gemini;
pub mod memory;
pub mod openai;
pub mod presets;
pub mod provider;

pub use anthropic::AnthropicProvider;
pub use catalog::{
    bundled_catalog, recommend_tier, should_offload_gpu, GpuDevice, HardwareProfile, ModelCatalog,
    ModelEntry, ModelFile, ModelRole,
};
pub use gemini::GeminiProvider;
pub use memory::{MemoryBudget, MemoryManager, MemorySlot};
pub use openai::OpenAiCompatProvider;
pub use presets::{cloud_presets, find_preset, PresetModel, ProviderKind, ProviderPreset};
pub use provider::{
    ChatMessage, GenerateOptions, LlmError, LlmProvider, MessageRole, StreamEvent, TokenStream,
};
