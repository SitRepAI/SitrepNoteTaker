//! Local on-device LLM inference (GGUF via llama.cpp).
//!
//! Mirrors [`crate::managers::transcription::TranscriptionManager`]: a single
//! model is loaded lazily, kept warm, and unloaded after an idle timeout. Models
//! are downloaded/managed by [`crate::managers::model::ModelManager`] (the same
//! machinery used for voice models) and distinguished by
//! [`crate::managers::model::ModelKind::Llm`].
//!
//! The engine is used to extract a structured task list from a transcript. Output
//! is constrained to valid JSON with a GBNF grammar derived from a JSON schema, so
//! parsing is reliable across model families.

use crate::managers::model::ModelManager;
use crate::settings::{get_settings, ModelUnloadTimeout, WhisperAcceleratorSetting};
use anyhow::{anyhow, Result};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
#[allow(deprecated)]
use llama_cpp_2::model::Special;
use llama_cpp_2::model::{AddBos, LlamaChatMessage, LlamaChatTemplate, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use log::{debug, error, info, warn};
use std::num::NonZeroU32;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime};
use tauri::AppHandle;

/// Maximum context window. Capped further by the model's trained context length.
const MAX_CONTEXT_TOKENS: u32 = 8192;
/// Maximum number of tokens to generate for a task list.
const MAX_OUTPUT_TOKENS: usize = 1536;

/// A loaded LLM model. The [`LlamaModel`] is owned and kept warm; a fresh
/// [`llama_cpp_2::context::LlamaContext`] is created per generation (contexts
/// borrow the model, so they cannot be stored alongside it).
struct LoadedLlm {
    model_id: String,
    model: LlamaModel,
    template: LlamaChatTemplate,
}

/// Process-global llama.cpp backend. `LlamaBackend::init()` must run exactly once
/// per process; subsequent model loads reuse it.
fn global_backend() -> Result<&'static LlamaBackend> {
    static BACKEND: OnceLock<std::result::Result<LlamaBackend, String>> = OnceLock::new();
    BACKEND
        .get_or_init(|| {
            let mut backend = LlamaBackend::init().map_err(|e| e.to_string())?;
            // llama.cpp logs are extremely verbose; silence them.
            backend.void_logs();
            Ok(backend)
        })
        .as_ref()
        .map_err(|e| anyhow!("Failed to initialize llama.cpp backend: {}", e))
}

/// Number of GPU layers to offload, honoring the user's accelerator preference.
/// `Cpu` forces CPU-only; otherwise offload everything (llama.cpp clamps to the
/// number of layers the build/hardware actually supports).
fn gpu_layers(app_handle: &AppHandle) -> u32 {
    match get_settings(app_handle).whisper_accelerator {
        WhisperAcceleratorSetting::Cpu => 0,
        _ => u32::MAX,
    }
}

#[derive(Clone)]
pub struct LlmManager {
    engine: Arc<Mutex<Option<LoadedLlm>>>,
    model_manager: Arc<ModelManager>,
    app_handle: AppHandle,
    last_activity: Arc<AtomicU64>,
    shutdown_signal: Arc<AtomicBool>,
}

impl LlmManager {
    pub fn new(app_handle: &AppHandle, model_manager: Arc<ModelManager>) -> Result<Self> {
        let manager = Self {
            engine: Arc::new(Mutex::new(None)),
            model_manager,
            app_handle: app_handle.clone(),
            last_activity: Arc::new(AtomicU64::new(Self::now_ms())),
            shutdown_signal: Arc::new(AtomicBool::new(false)),
        };

        // Idle watcher: unload the (multi-GB) LLM after the configured timeout so
        // it doesn't sit in memory alongside the voice model indefinitely.
        {
            let app_handle = app_handle.clone();
            let manager = manager.clone();
            let shutdown_signal = manager.shutdown_signal.clone();
            thread::spawn(move || {
                debug!("LLM idle watcher thread started");
                while !shutdown_signal.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_secs(10));
                    if shutdown_signal.load(Ordering::Relaxed) {
                        break;
                    }

                    let timeout = get_settings(&app_handle).model_unload_timeout;
                    // `Immediately` is handled right after each generation.
                    if timeout == ModelUnloadTimeout::Immediately {
                        continue;
                    }

                    if let Some(limit_seconds) = timeout.to_seconds() {
                        let last = manager.last_activity.load(Ordering::Relaxed);
                        let idle_ms = Self::now_ms().saturating_sub(last);
                        if idle_ms > limit_seconds * 1000 && manager.is_loaded() {
                            info!("LLM idle for {}s, unloading", idle_ms / 1000);
                            manager.unload();
                        }
                    }
                }
                debug!("LLM idle watcher thread shutting down");
            });
        }

        Ok(manager)
    }

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    fn touch_activity(&self) {
        self.last_activity.store(Self::now_ms(), Ordering::Relaxed);
    }

    /// Lock the engine, recovering from poison if a previous generation panicked.
    fn lock_engine(&self) -> MutexGuard<'_, Option<LoadedLlm>> {
        self.engine.lock().unwrap_or_else(|poisoned| {
            warn!("LLM engine mutex was poisoned, recovering");
            poisoned.into_inner()
        })
    }

    pub fn is_loaded(&self) -> bool {
        self.lock_engine().is_some()
    }

    /// Id of the currently loaded model, if any.
    pub fn current_model_id(&self) -> Option<String> {
        self.lock_engine().as_ref().map(|l| l.model_id.clone())
    }

    pub fn unload(&self) {
        let mut engine = self.lock_engine();
        if engine.is_some() {
            *engine = None;
            debug!("LLM model unloaded");
        }
    }

    /// Load `model_id` into `slot` if it isn't already the active model.
    fn ensure_loaded(&self, slot: &mut Option<LoadedLlm>, model_id: &str) -> Result<()> {
        if slot.as_ref().map(|l| l.model_id.as_str()) == Some(model_id) {
            return Ok(());
        }

        // Drop any previously loaded model first to free memory before loading.
        *slot = None;

        let backend = global_backend()?;
        let path = self.model_manager.get_model_path(model_id)?;
        info!("Loading LLM model '{}' from {:?}", model_id, path);

        let model_params =
            LlamaModelParams::default().with_n_gpu_layers(gpu_layers(&self.app_handle));
        let model = LlamaModel::load_from_file(backend, &path, &model_params)
            .map_err(|e| anyhow!("Failed to load LLM model '{}': {}", model_id, e))?;

        // Prefer the chat template embedded in the GGUF; fall back to ChatML.
        let template = match model.chat_template(None) {
            Ok(t) => t,
            Err(e) => {
                warn!(
                    "Model '{}' has no embedded chat template ({}); falling back to ChatML",
                    model_id, e
                );
                LlamaChatTemplate::new("chatml")
                    .map_err(|e| anyhow!("Failed to build fallback chat template: {}", e))?
            }
        };

        *slot = Some(LoadedLlm {
            model_id: model_id.to_string(),
            model,
            template,
        });
        info!("LLM model '{}' loaded", model_id);
        Ok(())
    }

    /// Generate text from `system_prompt` + `transcript`, constrained to match
    /// `json_schema` (a JSON Schema string). Blocking and CPU/GPU-heavy — callers
    /// must run this off the async runtime (e.g. `tokio::task::spawn_blocking`).
    pub fn generate(
        &self,
        model_id: &str,
        system_prompt: &str,
        transcript: &str,
        json_schema: &str,
    ) -> Result<String> {
        let mut engine = self.lock_engine();
        self.ensure_loaded(&mut engine, model_id)?;
        let loaded = engine
            .as_ref()
            .ok_or_else(|| anyhow!("LLM model failed to load"))?;

        // Catch panics from the FFI layer so the mutex isn't left poisoned and the
        // app stays alive. On panic we drop the (possibly corrupt) model.
        let result = catch_unwind(AssertUnwindSafe(|| {
            Self::run_generation(loaded, system_prompt, transcript, json_schema)
        }));

        self.touch_activity();

        match result {
            Ok(text) => text,
            Err(_) => {
                error!("LLM generation panicked; unloading model");
                *engine = None;
                Err(anyhow!("LLM generation failed unexpectedly"))
            }
        }
    }

    /// Core decode loop. Separated so it can be wrapped in `catch_unwind`.
    fn run_generation(
        loaded: &LoadedLlm,
        system_prompt: &str,
        transcript: &str,
        json_schema: &str,
    ) -> Result<String> {
        let backend = global_backend()?;
        let model = &loaded.model;

        // Build the prompt via the model's chat template. Some families (e.g.
        // Gemma) reject a `system` role, so fall back to folding the system text
        // into the user turn.
        let prompt = build_prompt(model, &loaded.template, system_prompt, transcript)?;
        let tokens = model
            .str_to_token(&prompt, AddBos::Always)
            .map_err(|e| anyhow!("Failed to tokenize prompt: {}", e))?;

        if tokens.is_empty() {
            return Err(anyhow!("Prompt tokenized to zero tokens"));
        }

        // Context sized to fit prompt + output, capped by the model's training ctx.
        let needed = tokens.len() as u32 + MAX_OUTPUT_TOKENS as u32 + 16;
        let n_ctx = needed
            .min(model.n_ctx_train())
            .min(MAX_CONTEXT_TOKENS)
            .max(512);
        if tokens.len() as u32 >= n_ctx {
            return Err(anyhow!(
                "Transcript is too long for this model's context window ({} tokens)",
                n_ctx
            ));
        }

        let threads = thread::available_parallelism()
            .map(|n| n.get() as i32)
            .unwrap_or(4);
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(n_ctx))
            .with_n_batch(n_ctx)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut ctx = model
            .new_context(backend, ctx_params)
            .map_err(|e| anyhow!("Failed to create LLM context: {}", e))?;

        // Constrain output to valid JSON matching the task schema.
        let grammar = llama_cpp_2::json_schema_to_grammar(json_schema)
            .map_err(|e| anyhow!("Failed to build JSON grammar: {}", e))?;
        let grammar_sampler = LlamaSampler::grammar(model, &grammar, "root")
            .map_err(|e| anyhow!("Failed to build grammar sampler: {}", e))?;
        let mut sampler = LlamaSampler::chain_simple([grammar_sampler, LlamaSampler::greedy()]);

        // Decode the prompt.
        let mut batch = LlamaBatch::new(n_ctx as usize, 1);
        let last_idx = tokens.len() - 1;
        for (i, token) in tokens.iter().enumerate() {
            batch
                .add(*token, i as i32, &[0], i == last_idx)
                .map_err(|e| anyhow!("Failed to add prompt token to batch: {}", e))?;
        }
        ctx.decode(&mut batch)
            .map_err(|e| anyhow!("Failed to decode prompt: {}", e))?;

        // Generation loop.
        let mut output = String::new();
        let mut sample_idx = batch.n_tokens() - 1;
        let mut n_cur = tokens.len() as i32;

        for _ in 0..MAX_OUTPUT_TOKENS {
            let token = sampler.sample(&ctx, sample_idx);
            if model.is_eog_token(token) {
                break;
            }

            #[allow(deprecated)]
            if let Ok(piece) = model.token_to_str(token, Special::Plaintext) {
                output.push_str(&piece);
            }

            batch.clear();
            batch
                .add(token, n_cur, &[0], true)
                .map_err(|e| anyhow!("Failed to add generated token to batch: {}", e))?;
            n_cur += 1;
            sample_idx = 0; // single-token batch: logits at index 0
            ctx.decode(&mut batch)
                .map_err(|e| anyhow!("Failed to decode token: {}", e))?;
        }

        Ok(output)
    }
}

/// Apply the chat template, folding the system prompt into the user turn if the
/// model's template rejects a dedicated system role.
fn build_prompt(
    model: &LlamaModel,
    template: &LlamaChatTemplate,
    system_prompt: &str,
    transcript: &str,
) -> Result<String> {
    let sys = LlamaChatMessage::new("system".to_string(), system_prompt.to_string())
        .map_err(|e| anyhow!("Failed to build system message: {}", e))?;
    let user = LlamaChatMessage::new("user".to_string(), transcript.to_string())
        .map_err(|e| anyhow!("Failed to build user message: {}", e))?;

    if let Ok(prompt) = model.apply_chat_template(template, &[sys, user], true) {
        return Ok(prompt);
    }

    // Fallback: merge system + transcript into a single user message.
    debug!("Chat template rejected system role; folding it into the user turn");
    let merged = format!("{}\n\n{}", system_prompt.trim(), transcript);
    let user_only = LlamaChatMessage::new("user".to_string(), merged)
        .map_err(|e| anyhow!("Failed to build merged user message: {}", e))?;
    model
        .apply_chat_template(template, &[user_only], true)
        .map_err(|e| anyhow!("Failed to apply chat template: {}", e))
}
