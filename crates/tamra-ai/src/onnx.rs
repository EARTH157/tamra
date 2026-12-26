//! Dynamic ONNX Runtime wrappers for `bge-m3` embeddings, `bge-reranker-v2-m3`, and `PP-OCRv5`.
//!
//! Uses `ort`'s `load-dynamic` mode so compiling Tamra never downloads ONNX binaries and missing
//! runtimes degrade cleanly with `AiError::RuntimeUnavailable`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ndarray::Array2;
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use tamra_store::EMBEDDING_DIM;
use tokenizers::Tokenizer;

use crate::error::AiError;
use crate::traits::{Embedder, OcrEngine, OcrPageOutput, Reranker};

pub const BGE_M3_MODEL_ID: &str = "bge-m3-int8@Xenova/bge-m3:4de13258";
const EMBED_BATCH_SIZE: usize = 16;
const MAX_TOKENS: usize = 512;

static ORT_ENV: OnceLock<Result<Environment, String>> = OnceLock::new();

/// Keep intra-op threads bounded so indexing/reranking does not starve UI & HTTP threads.
pub fn bounded_intra_op_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 8))
        .unwrap_or(4)
}

fn find_ort_dylib(custom_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = custom_path {
        return p.is_file().then(|| p.to_path_buf());
    }
    if let Ok(env_path) = std::env::var("TAMRA_ORT_PATH") {
        let p = PathBuf::from(env_path.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["onnxruntime.dll"]
    } else if cfg!(target_os = "macos") {
        &["libonnxruntime.dylib"]
    } else {
        &["libonnxruntime.so"]
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn init_ort_runtime(custom_dylib: Option<&Path>) -> Result<&'static Environment, AiError> {
    if let Some(custom) = custom_dylib {
        if !custom.is_file() {
            return Err(AiError::RuntimeUnavailable(format!(
                "ONNX Runtime library not found at {}",
                custom.display()
            )));
        }
    }
    let res = ORT_ENV.get_or_init(|| {
        let dylib = find_ort_dylib(custom_dylib).ok_or_else(|| {
            "ONNX Runtime shared library not found; set TAMRA_ORT_PATH or bundle it with the app"
                .to_string()
        })?;
        ort::init_from(&dylib)
            .map_err(|e| e.to_string())?
            .with_name("tamra")
            .build()
            .map_err(|e| e.to_string())
    });
    res.as_ref().map_err(|e| AiError::RuntimeUnavailable(e.clone()))
}

fn build_session(env: &Environment, model_path: &Path) -> Result<Session, AiError> {
    let threads = bounded_intra_op_threads();
    Session::builder(env)
        .map_err(|e| AiError::Inference(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| AiError::Inference(e.to_string()))?
        .with_intra_threads(threads)
        .map_err(|e| AiError::Inference(e.to_string()))?
        .commit_from_file(model_path)
        .map_err(|e| AiError::Inference(e.to_string()))
}

fn check_model_file(path: &Path) -> Result<(), AiError> {
    if !path.is_file() {
        return Err(AiError::ModelMissing(path.display().to_string()));
    }
    Ok(())
}

/// ONNX Runtime `bge-m3` dense embedder producing L2-normalized 1024-dim CLS vectors.
pub struct OnnxEmbedder {
    model_id: String,
    tokenizer: Tokenizer,
    session: Mutex<Session>,
}

impl OnnxEmbedder {
    pub fn load(model_dir: &Path, dylib_opt: Option<&Path>) -> Result<Self, AiError> {
        let model_path = model_dir.join("model.onnx");
        let tok_path = model_dir.join("tokenizer.json");
        check_model_file(&model_path)?;
        check_model_file(&tok_path)?;
        let env = init_ort_runtime(dylib_opt)?;

        let mut tokenizer =
            Tokenizer::from_file(&tok_path).map_err(|e| AiError::Tokenizer(e.to_string()))?;
        let _ = tokenizer.with_truncation(Some(tokenizers::TruncationParams {
            max_length: MAX_TOKENS,
            ..Default::default()
        }));
        tokenizer.with_padding(Some(tokenizers::PaddingParams::default()));
        let session = build_session(env, &model_path)?;
        Ok(Self {
            model_id: BGE_M3_MODEL_ID.to_string(),
            tokenizer,
            session: Mutex::new(session),
        })
    }
}

impl Embedder for OnnxEmbedder {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, AiError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let mut results = Vec::with_capacity(texts.len());
        let mut session = self
            .session
            .lock()
            .map_err(|_| AiError::Inference("embedder session lock poisoned".into()))?;
        let needs_token_type = session
            .inputs()
            .iter()
            .any(|i| i.name() == "token_type_ids");

        for chunk in texts.chunks(EMBED_BATCH_SIZE) {
            let batch_inputs: Vec<&str> = chunk.iter().map(String::as_str).collect();
            let encodings = self
                .tokenizer
                .encode_batch(batch_inputs, true)
                .map_err(|e| AiError::Tokenizer(e.to_string()))?;
            let batch_size = encodings.len();
            let seq_len = encodings.iter().map(|e| e.len()).max().unwrap_or(1);

            let mut ids = Array2::<i64>::zeros((batch_size, seq_len));
            let mut mask = Array2::<i64>::zeros((batch_size, seq_len));
            for (row, enc) in encodings.iter().enumerate() {
                for (col, (&id, &m)) in enc
                    .get_ids()
                    .iter()
                    .zip(enc.get_attention_mask().iter())
                    .enumerate()
                {
                    ids[[row, col]] = id as i64;
                    mask[[row, col]] = m as i64;
                }
            }
            let ids_tensor =
                Tensor::from_array(ids).map_err(|e| AiError::Inference(e.to_string()))?;
            let mask_tensor =
                Tensor::from_array(mask).map_err(|e| AiError::Inference(e.to_string()))?;

            let outputs = if needs_token_type {
                let type_ids = Array2::<i64>::zeros((batch_size, seq_len));
                let type_tensor =
                    Tensor::from_array(type_ids).map_err(|e| AiError::Inference(e.to_string()))?;
                session
                    .run(ort::inputs![
                        "input_ids" => ids_tensor,
                        "attention_mask" => mask_tensor,
                        "token_type_ids" => type_tensor,
                    ])
                    .map_err(|e| AiError::Inference(e.to_string()))?
            } else {
                session
                    .run(ort::inputs![
                        "input_ids" => ids_tensor,
                        "attention_mask" => mask_tensor,
                    ])
                    .map_err(|e| AiError::Inference(e.to_string()))?
            };

            let (shape, data) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| AiError::Inference(e.to_string()))?;
            let dims = shape.as_ref();
            if dims.len() != 3 || dims[2] as usize != EMBEDDING_DIM {
                return Err(AiError::Inference(format!(
                    "unexpected embedding output shape: {dims:?}"
                )));
            }
            let cur_seq = dims[1] as usize;
            let hidden = dims[2] as usize;
            for b in 0..batch_size {
                let start = b * cur_seq * hidden; // CLS token at seq position 0
                let mut vec = data[start..start + hidden].to_vec();
                let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
                if norm > 0.0 {
                    for v in &mut vec {
                        *v /= norm;
                    }
                }
                results.push(vec);
            }
        }
        Ok(results)
    }
}

/// ONNX Runtime `bge-reranker-v2-m3` cross-encoder returning sigmoid relevance probabilities.
pub struct OnnxReranker {
    tokenizer: Tokenizer,
    session: Mutex<Session>,
}

impl OnnxReranker {
    pub fn load(model_dir: &Path, dylib_opt: Option<&Path>) -> Result<Self, AiError> {
        let model_path = model_dir.join("model.onnx");
        let tok_path = model_dir.join("tokenizer.json");
        check_model_file(&model_path)?;
        check_model_file(&tok_path)?;
        let env = init_ort_runtime(dylib_opt)?;

        let mut tokenizer =
            Tokenizer::from_file(&tok_path).map_err(|e| AiError::Tokenizer(e.to_string()))?;
        let _ = tokenizer.with_truncation(Some(tokenizers::TruncationParams {
            max_length: MAX_TOKENS,
            ..Default::default()
        }));
        tokenizer.with_padding(Some(tokenizers::PaddingParams::default()));
        let session = build_session(env, &model_path)?;
        Ok(Self {
            tokenizer,
            session: Mutex::new(session),
        })
    }
}

impl Reranker for OnnxReranker {
    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>, AiError> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let pairs: Vec<(&str, &str)> = passages.iter().map(|p| (query, p.as_str())).collect();
        let encodings = self
            .tokenizer
            .encode_batch(pairs, true)
            .map_err(|e| AiError::Tokenizer(e.to_string()))?;
        let batch_size = encodings.len();
        let seq_len = encodings.iter().map(|e| e.len()).max().unwrap_or(1);

        let mut ids = Array2::<i64>::zeros((batch_size, seq_len));
        let mut mask = Array2::<i64>::zeros((batch_size, seq_len));
        for (row, enc) in encodings.iter().enumerate() {
            for (col, (&id, &m)) in enc
                .get_ids()
                .iter()
                .zip(enc.get_attention_mask().iter())
                .enumerate()
            {
                ids[[row, col]] = id as i64;
                mask[[row, col]] = m as i64;
            }
        }
        let ids_tensor = Tensor::from_array(ids).map_err(|e| AiError::Inference(e.to_string()))?;
        let mask_tensor =
            Tensor::from_array(mask).map_err(|e| AiError::Inference(e.to_string()))?;
        let mut session = self
            .session
            .lock()
            .map_err(|_| AiError::Inference("reranker session lock poisoned".into()))?;
        let outputs = session
            .run(ort::inputs![
                "input_ids" => ids_tensor,
                "attention_mask" => mask_tensor,
            ])
            .map_err(|e| AiError::Inference(e.to_string()))?;
        let (_, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| AiError::Inference(e.to_string()))?;
        let scores = data
            .iter()
            .take(batch_size)
            .map(|&logit| 1.0 / (1.0 + (-logit).exp()))
            .collect();
        Ok(scores)
    }
}

/// ONNX Runtime `PP-OCRv5` session bundle (detection + Thai recognizer + Chinese fallback recognizer).
///
/// The Phase 1b scaffold validates and loads all three sessions dynamically; full DB contour
/// extraction and rotated CTC crop decoding land in the Phase 1b OCR geometry follow-up.
pub struct OnnxOcrEngine {
    _det: Mutex<Session>,
    _rec_th: Mutex<Session>,
    _rec_ch: Mutex<Session>,
}

impl OnnxOcrEngine {
    pub fn load(model_dir: &Path, dylib_opt: Option<&Path>) -> Result<Self, AiError> {
        let det_path = model_dir.join("ch_PP-OCRv5_det_mobile.onnx");
        let rec_th_path = model_dir.join("th_PP-OCRv5_rec_mobile.onnx");
        let rec_ch_path = model_dir.join("ch_PP-OCRv5_rec_mobile.onnx");
        check_model_file(&det_path)?;
        check_model_file(&rec_th_path)?;
        check_model_file(&rec_ch_path)?;
        let env = init_ort_runtime(dylib_opt)?;

        Ok(Self {
            _det: Mutex::new(build_session(env, &det_path)?),
            _rec_th: Mutex::new(build_session(env, &rec_th_path)?),
            _rec_ch: Mutex::new(build_session(env, &rec_ch_path)?),
        })
    }
}

impl OcrEngine for OnnxOcrEngine {
    fn read_rgb(&self, width: u32, height: u32, rgb: &[u8]) -> Result<OcrPageOutput, AiError> {
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(3);
        if rgb.len() != expected {
            return Err(AiError::Inference(format!(
                "expected {expected} RGB bytes for {width}x{height}, got {}",
                rgb.len()
            )));
        }
        Err(AiError::Inference(
            "PP-OCRv5 line geometry & CTC decoding pending Phase 2 OCR pass".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_models_and_dylib_degrade_cleanly() {
        let dir = Path::new("/nonexistent/tamra-ai-models");
        let missing_model = OnnxEmbedder::load(dir, None);
        assert!(matches!(missing_model, Err(AiError::ModelMissing(_))));

        let missing_dylib = Path::new("/nonexistent/libonnxruntime.so");
        let err = init_ort_runtime(Some(missing_dylib));
        assert!(matches!(err, Err(AiError::RuntimeUnavailable(_))));
    }
}
