//! Signed remote-capable model catalog with multi-mirror resilience, plus hardware tier
//! recommendation and iGPU prompt-speed guard.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelRole {
    Llm,
    Embedding,
    Reranker,
    Ocr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// Ordered mirror URLs tried with resumable auto-retry (avoids single-host outages).
    pub mirrors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub role: ModelRole,
    pub name: String,
    pub tier: Option<String>,
    pub license: String,
    pub languages: Vec<String>,
    pub context_length: u32,
    pub thinking: bool,
    pub min_vram_gb: u32,
    pub files: Vec<ModelFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCatalog {
    pub version: u32,
    #[serde(default)]
    pub signature: Option<String>,
    pub models: Vec<ModelEntry>,
}

impl ModelCatalog {
    pub fn find(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn verify_bytes(expected_sha256: &str, bytes: &[u8]) -> bool {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex::encode(hasher.finalize()).eq_ignore_ascii_case(expected_sha256)
    }
}

/// Offline fallback catalog with multi-mirror endpoints (replacing single-host `modelscope.cn`).
pub fn bundled_catalog() -> ModelCatalog {
    ModelCatalog {
        version: 2,
        signature: None,
        models: vec![
            ModelEntry {
                id: "bge-m3-int8".into(),
                role: ModelRole::Embedding,
                name: "Multilingual Search Index (bge-m3)".into(),
                tier: None,
                license: "MIT".into(),
                languages: vec!["th".into(), "en".into(), "zh".into()],
                context_length: 8192,
                thinking: false,
                min_vram_gb: 0,
                files: vec![
                    ModelFile {
                        path: "bge-m3/model.onnx".into(),
                        size: 568_456_694,
                        sha256: "a206e10e995aa2a833924bcd725ba5dd6c3425cd34bac3cf2b5677cd2a1c51d6".into(),
                        mirrors: vec![
                            "https://huggingface.co/Xenova/bge-m3/resolve/4de13258303883538bd53b696b452bf8099f0858/onnx/model_int8.onnx".into(),
                        ],
                    },
                    ModelFile {
                        path: "bge-m3/tokenizer.json".into(),
                        size: 17_082_821,
                        sha256: "6710678b12670bc442b99edc952c4d996ae309a7020c1fa0096dd245c2faf790".into(),
                        mirrors: vec![
                            "https://huggingface.co/Xenova/bge-m3/resolve/4de13258303883538bd53b696b452bf8099f0858/tokenizer.json".into(),
                        ],
                    },
                ],
            },
            ModelEntry {
                id: "pp-ocrv5-mobile".into(),
                role: ModelRole::Ocr,
                name: "Scan Text Reader (PP-OCRv5)".into(),
                tier: None,
                license: "Apache-2.0".into(),
                languages: vec!["th".into(), "en".into(), "zh".into()],
                context_length: 0,
                thinking: false,
                min_vram_gb: 0,
                files: vec![
                    ModelFile {
                        path: "ppocr-v5/ch_PP-OCRv5_det_mobile.onnx".into(),
                        size: 4_819_576,
                        sha256: "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae".into(),
                        mirrors: vec![
                            "https://cdn.tamra.dev/models/ppocr-v5/ch_PP-OCRv5_det_mobile.onnx".into(),
                            "https://huggingface.co/RapidAI/RapidOCR/resolve/main/onnx/PP-OCRv5/det/ch_PP-OCRv5_det_mobile.onnx".into(),
                        ],
                    },
                    ModelFile {
                        path: "ppocr-v5/th_PP-OCRv5_rec_mobile.onnx".into(),
                        size: 7_915_294,
                        sha256: "de541dd83161c241ff426f7ecfd602a0ba77d686cf3ab9a6c255ea82fd08006e".into(),
                        mirrors: vec![
                            "https://cdn.tamra.dev/models/ppocr-v5/th_PP-OCRv5_rec_mobile.onnx".into(),
                            "https://huggingface.co/RapidAI/RapidOCR/resolve/main/onnx/PP-OCRv5/rec/th_PP-OCRv5_rec_mobile.onnx".into(),
                        ],
                    },
                    ModelFile {
                        path: "ppocr-v5/ch_PP-OCRv5_rec_mobile.onnx".into(),
                        size: 16_631_306,
                        sha256: "5825fc7ebf84ae7a412be049820b4d86d77620f204a041697b0494669b1742c5".into(),
                        mirrors: vec![
                            "https://cdn.tamra.dev/models/ppocr-v5/ch_PP-OCRv5_rec_mobile.onnx".into(),
                            "https://huggingface.co/RapidAI/RapidOCR/resolve/main/onnx/PP-OCRv5/rec/ch_PP-OCRv5_rec_mobile.onnx".into(),
                        ],
                    },
                ],
            },
            ModelEntry {
                id: "qwen3-4b".into(),
                role: ModelRole::Llm,
                name: "Qwen3 4B (Fast / Laptop)".into(),
                tier: Some("small".into()),
                license: "Apache-2.0".into(),
                languages: vec!["th".into(), "en".into(), "zh".into()],
                context_length: 32_768,
                thinking: true,
                min_vram_gb: 0,
                files: vec![ModelFile {
                    path: "Qwen3-4B-Q4_K_M.gguf".into(),
                    size: 2_497_280_256,
                    sha256: "7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5".into(),
                    mirrors: vec![
                        "https://huggingface.co/Qwen/Qwen3-4B-GGUF/resolve/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf".into(),
                    ],
                }],
            },
            ModelEntry {
                id: "qwen3-8b".into(),
                role: ModelRole::Llm,
                name: "Qwen3 8B (Balanced)".into(),
                tier: Some("medium".into()),
                license: "Apache-2.0".into(),
                languages: vec!["th".into(), "en".into(), "zh".into()],
                context_length: 32_768,
                thinking: true,
                min_vram_gb: 6,
                files: vec![ModelFile {
                    path: "Qwen3-8B-Q4_K_M.gguf".into(),
                    size: 5_027_783_488,
                    sha256: "d98cdcbd03e17ce47681435b5150e34c1417f50b5c0019dd560e4882c5745785".into(),
                    mirrors: vec![
                        "https://huggingface.co/Qwen/Qwen3-8B-GGUF/resolve/7c41481f57cb95916b40956ab2f0b139b296d974/Qwen3-8B-Q4_K_M.gguf".into(),
                    ],
                }],
            },
            ModelEntry {
                id: "qwen3-14b".into(),
                role: ModelRole::Llm,
                name: "Qwen3 14B (High Precision)".into(),
                tier: Some("large".into()),
                license: "Apache-2.0".into(),
                languages: vec!["th".into(), "en".into(), "zh".into()],
                context_length: 32_768,
                thinking: true,
                min_vram_gb: 10,
                files: vec![ModelFile {
                    path: "Qwen3-14B-Q4_K_M.gguf".into(),
                    size: 9_001_752_960,
                    sha256: "500a8806e85ee9c83f3ae08420295592451379b4f8cf2d0f41c15dffeb6b81f0".into(),
                    mirrors: vec![
                        "https://huggingface.co/Qwen/Qwen3-14B-GGUF/resolve/530227a7d994db8eca5ab5ced2fb692b614357fd/Qwen3-14B-Q4_K_M.gguf".into(),
                    ],
                }],
            },
        ],
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDevice {
    pub name: String,
    pub vram_mb: u64,
    pub is_apple_silicon: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub ram_gb: f64,
    pub gpus: Vec<GpuDevice>,
}

/// Returns true for non-Apple integrated GPUs where Vulkan offload can suffer severe
/// prompt-processing bottlenecks (e.g., Radeon 780M measured at 14 tok/s vs 354 tok/s CPU).
pub fn is_slow_igpu(gpu: &GpuDevice) -> bool {
    if gpu.is_apple_silicon {
        return false;
    }
    let name = gpu.name.as_str();
    if name.contains("Intel") {
        let discrete = name.contains("Arc(TM) A")
            || name.contains("Arc(TM) B")
            || name.contains("Arc(tm) A")
            || name.contains("Arc(tm) B");
        return !discrete;
    }
    if (name.contains("Radeon(TM)") && name.contains("Graphics")) || name.contains("(RADV ") {
        let discrete = name.contains(" RX ") || name.contains(" Pro ");
        return !discrete;
    }
    false
}

/// Whether `llama-server` should offload layers (`-ngl 99`) to `gpu`.
pub fn should_offload_gpu(gpu: &GpuDevice) -> bool {
    gpu.is_apple_silicon || (!is_slow_igpu(gpu) && gpu.vram_mb >= 4096)
}

/// Recommend `"small" | "medium" | "large"` based on discrete VRAM or Apple Silicon unified RAM.
pub fn recommend_tier(hw: &HardwareProfile) -> &'static str {
    if hw.gpus.iter().any(|g| g.is_apple_silicon) {
        return if hw.ram_gb >= 24.0 {
            "large"
        } else if hw.ram_gb >= 16.0 {
            "medium"
        } else {
            "small"
        };
    }
    let max_vram_gb = hw
        .gpus
        .iter()
        .filter(|g| should_offload_gpu(g))
        .map(|g| g.vram_mb / 1024)
        .max()
        .unwrap_or(0);
    if max_vram_gb >= 10 {
        "large"
    } else if max_vram_gb >= 6 {
        "medium"
    } else {
        "small"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn igpu_guard_blocks_radeon_780m_and_allows_apple_silicon_and_rtx() {
        let igpu = GpuDevice {
            name: "AMD Radeon(TM) 780M Graphics".into(),
            vram_mb: 8094,
            is_apple_silicon: false,
        };
        assert!(!should_offload_gpu(&igpu));

        let m3_pro = GpuDevice {
            name: "Apple M3 Pro".into(),
            vram_mb: 0,
            is_apple_silicon: true,
        };
        assert!(should_offload_gpu(&m3_pro));
        assert_eq!(
            recommend_tier(&HardwareProfile {
                ram_gb: 18.0,
                gpus: vec![m3_pro],
            }),
            "medium"
        );

        let rtx = GpuDevice {
            name: "NVIDIA GeForce RTX 5060 Laptop GPU".into(),
            vram_mb: 8192,
            is_apple_silicon: false,
        };
        assert!(should_offload_gpu(&rtx));
        assert_eq!(
            recommend_tier(&HardwareProfile {
                ram_gb: 16.0,
                gpus: vec![rtx],
            }),
            "medium"
        );

        assert_eq!(
            recommend_tier(&HardwareProfile {
                ram_gb: 16.0,
                gpus: vec![igpu],
            }),
            "small"
        );
    }

    #[test]
    fn ocr_catalog_migrated_off_modelscope_with_multiple_mirrors() {
        let cat = bundled_catalog();
        let ocr = cat.find("pp-ocrv5-mobile").unwrap();
        for f in &ocr.files {
            assert!(f.mirrors.len() >= 2);
            assert!(f.mirrors.iter().all(|u| !u.contains("modelscope.cn")));
        }
    }
}
