//! GGUF header metadata reader, `llama-server --list-devices` parser, and supervised local runtime.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};
use uuid::Uuid;

use crate::catalog::{should_offload_gpu, GpuDevice};
use crate::openai::OpenAiCompatProvider;
use crate::provider::LlmError;

const GGUF_MAGIC: &[u8; 4] = b"GGUF";
const MAX_STRING_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufMetadata {
    pub version: u32,
    pub tensor_count: u64,
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub context_length: Option<u32>,
}

fn read_u32(r: &mut impl Read) -> Result<u32, LlmError> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)
        .map_err(|e| LlmError::Decode(format!("gguf u32: {e}")))?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> Result<u64, LlmError> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)
        .map_err(|e| LlmError::Decode(format!("gguf u64: {e}")))?;
    Ok(u64::from_le_bytes(b))
}

fn read_gguf_string(r: &mut impl Read) -> Result<String, LlmError> {
    let len = read_u64(r)?;
    if len > MAX_STRING_BYTES {
        return Err(LlmError::Decode(format!("gguf string too large: {len}")));
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)
        .map_err(|e| LlmError::Decode(format!("gguf string: {e}")))?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn skip_bytes(r: &mut (impl Read + Seek), count: u64) -> Result<(), LlmError> {
    r.seek(SeekFrom::Current(count as i64))
        .map_err(|e| LlmError::Decode(format!("gguf skip: {e}")))?;
    Ok(())
}

fn skip_gguf_value(r: &mut (impl Read + Seek), vtype: u32) -> Result<(), LlmError> {
    match vtype {
        0 | 1 | 7 => skip_bytes(r, 1),          // u8, i8, bool
        2 | 3 => skip_bytes(r, 2),              // u16, i16
        4..=6 => skip_bytes(r, 4),          // u32, i32, f32
        10..=12 => skip_bytes(r, 8),        // u64, i64, f64
        8 => {
            let len = read_u64(r)?;
            skip_bytes(r, len)
        }
        9 => {
            let elem_type = read_u32(r)?;
            let count = read_u64(r)?;
            if count > 1_000_000 {
                return Err(LlmError::Decode(format!("gguf array too large: {count}")));
            }
            for _ in 0..count {
                skip_gguf_value(r, elem_type)?;
            }
            Ok(())
        }
        other => Err(LlmError::Decode(format!("unknown gguf value type: {other}"))),
    }
}

/// Read GGUF v2/v3 header metadata directly without spawning `llama-server`.
pub fn read_gguf_metadata(path: &Path) -> Result<GgufMetadata, LlmError> {
    let file = File::open(path).map_err(|e| LlmError::Config(format!("cannot open GGUF: {e}")))?;
    let mut reader = BufReader::new(file);
    read_gguf_metadata_from_reader(&mut reader)
}

pub fn read_gguf_metadata_from_reader(r: &mut (impl Read + Seek)) -> Result<GgufMetadata, LlmError> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)
        .map_err(|e| LlmError::Decode(format!("not a GGUF file: {e}")))?;
    if &magic != GGUF_MAGIC {
        return Err(LlmError::Decode("invalid GGUF magic header".into()));
    }
    let version = read_u32(r)?;
    if !(2..=3).contains(&version) {
        return Err(LlmError::Decode(format!(
            "unsupported GGUF version: {version}"
        )));
    }
    let tensor_count = read_u64(r)?;
    let kv_count = read_u64(r)?;

    let mut architecture: Option<String> = None;
    let mut name: Option<String> = None;
    let mut context_length: Option<u32> = None;
    let mut arch_ctx_keys: HashMap<String, u32> = HashMap::new();

    for _ in 0..kv_count.min(4096) {
        let key = read_gguf_string(r)?;
        let vtype = read_u32(r)?;
        if key == "general.architecture" && vtype == 8 {
            architecture = Some(read_gguf_string(r)?);
        } else if key == "general.name" && vtype == 8 {
            name = Some(read_gguf_string(r)?);
        } else if key.ends_with(".context_length") && (vtype == 4 || vtype == 5) {
            let val = read_u32(r)?;
            arch_ctx_keys.insert(key, val);
        } else if key.ends_with(".context_length") && vtype == 10 {
            let val = read_u64(r)? as u32;
            arch_ctx_keys.insert(key, val);
        } else {
            skip_gguf_value(r, vtype)?;
        }
    }

    if let Some(arch) = &architecture {
        context_length = arch_ctx_keys
            .get(&format!("{arch}.context_length"))
            .copied();
    }
    if context_length.is_none() {
        context_length = arch_ctx_keys.values().copied().next();
    }

    Ok(GgufMetadata {
        version,
        tensor_count,
        architecture,
        name,
        context_length,
    })
}

/// Parse `llama-server --list-devices` lines (Vulkan, CUDA, Metal/Apple Silicon).
pub fn parse_llama_devices(stdout: &str) -> Vec<GpuDevice> {
    let mut gpus = Vec::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        let Some((backend_part, rest)) = line.split_once(':') else {
            continue;
        };
        if !backend_part.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let rest = rest.trim();
        let Some(open_paren) = rest.rfind('(') else {
            continue;
        };
        let name = rest[..open_paren].trim().to_string();
        let inside = rest[open_paren + 1..].trim_end_matches(')');
        let mib = inside
            .split_whitespace()
            .next()
            .and_then(|tok| tok.parse::<u64>().ok())
            .unwrap_or(0);
        let is_apple_silicon = backend_part.starts_with("Metal")
            || name.contains("Apple M1")
            || name.contains("Apple M2")
            || name.contains("Apple M3")
            || name.contains("Apple M4")
            || name.contains("Apple M5");
        if !name.is_empty() {
            gpus.push(GpuDevice {
                name,
                vram_mb: mib,
                is_apple_silicon,
            });
        }
    }
    gpus
}

#[derive(Debug, Clone)]
pub struct LlamaServerConfig {
    pub executable: PathBuf,
    pub model_path: PathBuf,
    pub context_size: u32,
    pub port: u16,
    pub api_key: String,
    pub gpu: Option<GpuDevice>,
}

impl LlamaServerConfig {
    pub fn build_args(&self) -> Vec<String> {
        let ngl = match &self.gpu {
            Some(g) if should_offload_gpu(g) => "99",
            _ => "0",
        };
        vec![
            "--model".into(),
            self.model_path.to_string_lossy().into_owned(),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            self.port.to_string(),
            "--api-key".into(),
            self.api_key.clone(),
            "--ctx-size".into(),
            self.context_size.to_string(),
            "-ngl".into(),
            ngl.into(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    path: PathBuf,
    size: u64,
    mtime_secs: u64,
}

struct RunningServer {
    child: Child,
    port: u16,
    api_key: String,
    model_path: PathBuf,
    context_size: u32,
}

/// Manages the supervised `llama-server` child process and caches GGUF header metadata.
pub struct LlamaServerSupervisor {
    running: Mutex<Option<RunningServer>>,
    metadata_cache: Mutex<HashMap<CacheKey, GgufMetadata>>,
    client: reqwest::Client,
}

impl Default for LlamaServerSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl LlamaServerSupervisor {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(None),
            metadata_cache: Mutex::new(HashMap::new()),
            client: reqwest::Client::new(),
        }
    }

    pub fn cached_gguf_metadata(&self, path: &Path) -> Result<GgufMetadata, LlmError> {
        let meta = std::fs::metadata(path)
            .map_err(|e| LlmError::Config(format!("cannot stat GGUF: {e}")))?;
        let mtime_secs = meta
            .modified()
            .unwrap_or(SystemTime::UNIX_EPOCH)
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let key = CacheKey {
            path: path.to_path_buf(),
            size: meta.len(),
            mtime_secs,
        };
        if let Ok(cache) = self.metadata_cache.lock() {
            if let Some(hit) = cache.get(&key) {
                return Ok(hit.clone());
            }
        }
        let parsed = read_gguf_metadata(path)?;
        if let Ok(mut cache) = self.metadata_cache.lock() {
            cache.insert(key, parsed.clone());
        }
        Ok(parsed)
    }

    /// Spawn `llama-server` on an ephemeral loopback port with a fresh per-launch API key,
    /// wait for `/health`, and return an `OpenAiCompatProvider` pointing to it.
    pub async fn start_and_wait(
        &self,
        executable: PathBuf,
        model_path: PathBuf,
        context_size: u32,
        gpu: Option<GpuDevice>,
        ready_timeout: Duration,
    ) -> Result<Arc<OpenAiCompatProvider>, LlmError> {
        self.stop().await;

        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| LlmError::Config(format!("failed to bind ephemeral port: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| LlmError::Config(e.to_string()))?
            .port();
        drop(listener);

        let api_key = Uuid::new_v4().to_string();
        let cfg = LlamaServerConfig {
            executable,
            model_path: model_path.clone(),
            context_size,
            port,
            api_key: api_key.clone(),
            gpu,
        };
        let args = cfg.build_args();
        let child = Command::new(&cfg.executable)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| LlmError::Config(format!("failed to launch llama-server: {e}")))?;

        {
            let mut slot = self
                .running
                .lock()
                .map_err(|_| LlmError::Config("llama supervisor lock poisoned".into()))?;
            *slot = Some(RunningServer {
                child,
                port,
                api_key: api_key.clone(),
                model_path: model_path.clone(),
                context_size,
            });
        }

        let health_url = format!("http://127.0.0.1:{port}/health");
        let deadline = tokio::time::Instant::now() + ready_timeout;
        while tokio::time::Instant::now() < deadline {
            if let Ok(resp) = self.client.get(&health_url).send().await {
                if resp.status().is_success() {
                    let model_name = model_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("local-model")
                        .to_string();
                    return Ok(Arc::new(OpenAiCompatProvider::new(
                        format!("http://127.0.0.1:{port}/v1"),
                        api_key,
                        model_name,
                        context_size,
                        true,
                    )));
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        self.stop().await;
        Err(LlmError::Config(
            "llama-server did not become healthy before timeout".into(),
        ))
    }

    pub fn running_info(&self) -> Option<(u16, PathBuf, u32)> {
        self.running
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| (r.port, r.model_path.clone(), r.context_size)))
    }

    pub async fn stop(&self) {
        let existing = self.running.lock().ok().and_then(|mut g| g.take());
        if let Some(mut srv) = existing {
            let _ = srv.child.kill().await;
            let _ = srv.child.wait().await;
            let _ = srv.api_key;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn write_test_string(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn parses_synthetic_gguf_v3_and_rejects_non_gguf() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes()); // version 3
        buf.extend_from_slice(&12u64.to_le_bytes()); // tensor_count
        buf.extend_from_slice(&3u64.to_le_bytes()); // kv_count

        write_test_string(&mut buf, "general.architecture");
        buf.extend_from_slice(&8u32.to_le_bytes()); // string
        write_test_string(&mut buf, "qwen3");

        write_test_string(&mut buf, "general.name");
        buf.extend_from_slice(&8u32.to_le_bytes());
        write_test_string(&mut buf, "Qwen3-8B-Q4_K_M");

        write_test_string(&mut buf, "qwen3.context_length");
        buf.extend_from_slice(&4u32.to_le_bytes()); // u32
        buf.extend_from_slice(&32768u32.to_le_bytes());

        let meta = read_gguf_metadata_from_reader(&mut Cursor::new(buf)).unwrap();
        assert_eq!(meta.version, 3);
        assert_eq!(meta.tensor_count, 12);
        assert_eq!(meta.architecture.as_deref(), Some("qwen3"));
        assert_eq!(meta.name.as_deref(), Some("Qwen3-8B-Q4_K_M"));
        assert_eq!(meta.context_length, Some(32768));

        assert!(read_gguf_metadata_from_reader(&mut Cursor::new(b"NOPE")).is_err());
    }

    #[test]
    fn parse_devices_and_igpu_guard_drive_ngl_flag() {
        let out = "\
  Vulkan0: AMD Radeon(TM) 780M Graphics (8094 MiB, 7689 MiB free)
  Vulkan1: NVIDIA GeForce RTX 5060 Laptop GPU (8192 MiB, 7900 MiB free)
  Metal0: Apple M3 Pro (18432 MiB, 14000 MiB free)
";
        let gpus = parse_llama_devices(out);
        assert_eq!(gpus.len(), 3);
        assert!(!gpus[0].is_apple_silicon);
        assert!(gpus[2].is_apple_silicon);

        let igpu_args = LlamaServerConfig {
            executable: PathBuf::from("llama-server"),
            model_path: PathBuf::from("m.gguf"),
            context_size: 8192,
            port: 9000,
            api_key: "secret".into(),
            gpu: Some(gpus[0].clone()),
        }
        .build_args();
        let ngl_idx = igpu_args.iter().position(|a| a == "-ngl").unwrap();
        assert_eq!(igpu_args[ngl_idx + 1], "0");

        let rtx_args = LlamaServerConfig {
            executable: PathBuf::from("llama-server"),
            model_path: PathBuf::from("m.gguf"),
            context_size: 16384,
            port: 9001,
            api_key: "secret".into(),
            gpu: Some(gpus[1].clone()),
        }
        .build_args();
        let rtx_ngl = rtx_args.iter().position(|a| a == "-ngl").unwrap();
        assert_eq!(rtx_args[rtx_ngl + 1], "99");

        let metal_args = LlamaServerConfig {
            executable: PathBuf::from("llama-server"),
            model_path: PathBuf::from("m.gguf"),
            context_size: 16384,
            port: 9002,
            api_key: "secret".into(),
            gpu: Some(gpus[2].clone()),
        }
        .build_args();
        let metal_ngl = metal_args.iter().position(|a| a == "-ngl").unwrap();
        assert_eq!(metal_args[metal_ngl + 1], "99");
    }
}
