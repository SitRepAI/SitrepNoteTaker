//! Local on-device LLM inference via a bundled `llama-server` sidecar.
//!
//! llama.cpp is NOT linked into the app: statically linking it alongside
//! whisper.cpp produces duplicate `ggml`/`gguf` symbols (the two vendor their
//! own copies of ggml). Instead we download the official prebuilt `llama-server`
//! for the platform, run it as a local HTTP server, and talk to it over
//! 127.0.0.1 using the OpenAI-compatible chat-completions API (reusing
//! [`crate::llm_client`]). A single server is kept warm and shut down after the
//! idle timeout, mirroring [`crate::managers::transcription::TranscriptionManager`].

use crate::managers::model::ModelManager;
use crate::settings::{
    get_settings, ModelUnloadTimeout, PostProcessProvider, WhisperAcceleratorSetting,
};
use anyhow::{anyhow, Result};
use flate2::read::GzDecoder;
use log::{debug, info};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use tauri::AppHandle;

/// Pinned llama.cpp release the `llama-server` binary is fetched from.
const LLAMA_RELEASE_TAG: &str = "b9789";
const SERVER_HOST: &str = "127.0.0.1";
const SERVER_PORT: u16 = 47813;
/// How long to wait for the server to load a model and report healthy.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(180);

/// A running `llama-server` child process bound to a specific model.
struct RunningServer {
    model_id: String,
    child: Child,
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone)]
pub struct LlmManager {
    server: Arc<Mutex<Option<RunningServer>>>,
    model_manager: Arc<ModelManager>,
    app_handle: AppHandle,
    last_activity: Arc<AtomicU64>,
    shutdown_signal: Arc<AtomicBool>,
}

/// Platform-specific `llama-server` release asset (filename suffix, is_zip).
/// `None` on unsupported platforms — task generation is then unavailable.
fn server_asset() -> Option<(&'static str, bool)> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return Some(("macos-arm64.tar.gz", false));
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        return Some(("macos-x64.tar.gz", false));
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return Some(("ubuntu-vulkan-x64.tar.gz", false));
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        return Some(("ubuntu-arm64.tar.gz", false));
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return Some(("win-vulkan-x64.zip", true));
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        return Some(("win-cpu-arm64.zip", true));
    }
    #[allow(unreachable_code)]
    None
}

fn server_exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

impl LlmManager {
    pub fn new(app_handle: &AppHandle, model_manager: Arc<ModelManager>) -> Result<Self> {
        let manager = Self {
            server: Arc::new(Mutex::new(None)),
            model_manager,
            app_handle: app_handle.clone(),
            last_activity: Arc::new(AtomicU64::new(Self::now_ms())),
            shutdown_signal: Arc::new(AtomicBool::new(false)),
        };

        // Idle watcher: shut the server down after the configured timeout so the
        // (multi-GB) model doesn't sit in memory indefinitely.
        {
            let app_handle = app_handle.clone();
            let manager = manager.clone();
            let shutdown_signal = manager.shutdown_signal.clone();
            std::thread::spawn(move || {
                while !shutdown_signal.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(10));
                    if shutdown_signal.load(Ordering::Relaxed) {
                        break;
                    }
                    let timeout = get_settings(&app_handle).model_unload_timeout;
                    if timeout == ModelUnloadTimeout::Immediately {
                        continue;
                    }
                    if let Some(limit_seconds) = timeout.to_seconds() {
                        let idle_ms = Self::now_ms()
                            .saturating_sub(manager.last_activity.load(Ordering::Relaxed));
                        if idle_ms > limit_seconds * 1000 && manager.is_loaded() {
                            info!("LLM server idle for {}s, shutting down", idle_ms / 1000);
                            manager.unload();
                        }
                    }
                }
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

    fn lock_server(&self) -> MutexGuard<'_, Option<RunningServer>> {
        self.server.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Whether a server process is currently running (and still alive).
    pub fn is_loaded(&self) -> bool {
        let mut guard = self.lock_server();
        if let Some(server) = guard.as_mut() {
            match server.child.try_wait() {
                Ok(Some(_)) => {
                    *guard = None; // process exited
                    false
                }
                _ => true,
            }
        } else {
            false
        }
    }

    pub fn current_model_id(&self) -> Option<String> {
        let mut guard = self.lock_server();
        if let Some(server) = guard.as_mut() {
            if matches!(server.child.try_wait(), Ok(Some(_))) {
                *guard = None;
                return None;
            }
            return Some(server.model_id.clone());
        }
        None
    }

    pub fn unload(&self) {
        let mut guard = self.lock_server();
        if guard.take().is_some() {
            debug!("LLM server stopped");
        }
    }

    /// Directory where the downloaded `llama-server` runtime lives.
    fn runtime_dir(&self) -> Result<PathBuf> {
        Ok(crate::portable::app_data_dir(&self.app_handle)
            .map_err(|e| anyhow!("Failed to get app data dir: {}", e))?
            .join("llama-runtime"))
    }

    /// Path to the `llama-server` binary, if already downloaded.
    fn existing_server_binary(&self) -> Option<PathBuf> {
        let dir = self.runtime_dir().ok()?;
        let p = dir.join(server_exe_name());
        p.exists().then_some(p)
    }

    /// Ensure the `llama-server` binary is present, downloading + extracting the
    /// platform release archive on first use. Returns the binary path.
    async fn ensure_server_binary(&self) -> Result<PathBuf> {
        if let Some(p) = self.existing_server_binary() {
            return Ok(p);
        }

        let (suffix, is_zip) = server_asset()
            .ok_or_else(|| anyhow!("Local LLM is not supported on this platform/architecture"))?;
        let asset = format!("llama-{}-bin-{}", LLAMA_RELEASE_TAG, suffix);
        let url = format!(
            "https://github.com/ggml-org/llama.cpp/releases/download/{}/{}",
            LLAMA_RELEASE_TAG, asset
        );
        let runtime_dir = self.runtime_dir()?;
        fs::create_dir_all(&runtime_dir)?;

        info!("Downloading llama-server runtime from {}", url);
        let bytes = reqwest::Client::new()
            .get(&url)
            .send()
            .await
            .map_err(|e| anyhow!("Failed to download llama-server: {}", e))?
            .error_for_status()
            .map_err(|e| anyhow!("Failed to download llama-server: {}", e))?
            .bytes()
            .await
            .map_err(|e| anyhow!("Failed to read llama-server download: {}", e))?;

        let archive_path = runtime_dir.join(&asset);
        fs::write(&archive_path, &bytes)?;

        // Extraction touches the filesystem and can be slow; keep it off the
        // async runtime.
        let runtime_dir_cloned = runtime_dir.clone();
        let archive_path_cloned = archive_path.clone();
        tokio::task::spawn_blocking(move || {
            extract_archive(&archive_path_cloned, &runtime_dir_cloned, is_zip)
        })
        .await
        .map_err(|e| anyhow!("Extraction task failed: {}", e))??;
        let _ = fs::remove_file(&archive_path);

        // The official archives nest the binaries under build/bin (or similar);
        // find llama-server anywhere in the tree and flatten its directory so the
        // binary sits next to its shared libraries.
        let found = find_file(&runtime_dir, server_exe_name())
            .ok_or_else(|| anyhow!("llama-server not found in downloaded archive"))?;
        let bin_dir = found.parent().unwrap().to_path_buf();
        let final_path = runtime_dir.join(server_exe_name());
        if bin_dir != runtime_dir {
            // Move every file from the binary's directory up into runtime_dir so
            // the loader finds the sibling libs next to the executable.
            for entry in fs::read_dir(&bin_dir)? {
                let entry = entry?;
                let dest = runtime_dir.join(entry.file_name());
                let _ = fs::rename(entry.path(), &dest);
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&final_path)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&final_path, perms)?;
        }

        info!("llama-server runtime ready at {:?}", final_path);
        Ok(final_path)
    }

    /// Number of layers to offload to the GPU, honoring the accelerator setting.
    fn gpu_layers(&self) -> i32 {
        match get_settings(&self.app_handle).whisper_accelerator {
            WhisperAcceleratorSetting::Cpu => 0,
            _ => 999,
        }
    }

    /// Start (or restart) the server for `model_id` if it isn't already running.
    fn ensure_server_started(&self, model_id: &str, server_bin: &Path) -> Result<()> {
        // Already running the right model?
        if self.current_model_id().as_deref() == Some(model_id) {
            return Ok(());
        }
        // Stop any server bound to a different model.
        self.unload();

        let model_path = self.model_manager.get_model_path(model_id)?;
        let runtime_dir = server_bin.parent().unwrap().to_path_buf();
        let ngl = self.gpu_layers();

        info!(
            "Starting llama-server for model '{}' on port {}",
            model_id, SERVER_PORT
        );
        let mut cmd = Command::new(server_bin);
        cmd.arg("-m")
            .arg(&model_path)
            .arg("--host")
            .arg(SERVER_HOST)
            .arg("--port")
            .arg(SERVER_PORT.to_string())
            .arg("-ngl")
            .arg(ngl.to_string())
            .arg("--no-webui")
            .current_dir(&runtime_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        // Ensure the loader finds the sibling shared libraries.
        #[cfg(target_os = "linux")]
        cmd.env("LD_LIBRARY_PATH", &runtime_dir);
        #[cfg(target_os = "macos")]
        cmd.env("DYLD_FALLBACK_LIBRARY_PATH", &runtime_dir);

        let child = cmd
            .spawn()
            .map_err(|e| anyhow!("Failed to start llama-server: {}", e))?;

        *self.lock_server() = Some(RunningServer {
            model_id: model_id.to_string(),
            child,
        });
        Ok(())
    }

    /// Poll the server's `/health` endpoint until it reports ready.
    async fn wait_for_health(&self) -> Result<()> {
        let url = format!("http://{}:{}/health", SERVER_HOST, SERVER_PORT);
        let client = reqwest::Client::new();
        let start = Instant::now();
        while start.elapsed() < HEALTH_TIMEOUT {
            // Bail out early if the process died (e.g. bad model / port in use).
            if !self.is_loaded() {
                return Err(anyhow!("llama-server exited before becoming ready"));
            }
            if let Ok(resp) = client.get(&url).send().await {
                if resp.status().is_success() {
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(anyhow!("llama-server did not become ready within timeout"))
    }

    /// Generate text from `system_prompt` + `transcript`, constrained to match
    /// `json_schema`. Downloads/starts the server as needed.
    pub async fn generate(
        &self,
        model_id: &str,
        system_prompt: &str,
        transcript: &str,
        json_schema: serde_json::Value,
    ) -> Result<String> {
        let server_bin = self.ensure_server_binary().await?;
        self.ensure_server_started(model_id, &server_bin)?;
        self.wait_for_health().await?;
        self.touch_activity();

        // Talk to the local server with the OpenAI-compatible client. llama-server
        // ignores the model name (it serves the model passed via -m) and needs no
        // API key. `supports_structured_output` drives the json_schema request.
        let provider = PostProcessProvider {
            id: "local-llm".to_string(),
            label: "Local LLM".to_string(),
            base_url: format!("http://{}:{}/v1", SERVER_HOST, SERVER_PORT),
            allow_base_url_edit: false,
            models_endpoint: None,
            supports_structured_output: true,
        };

        let content = crate::llm_client::send_chat_completion_with_schema(
            &provider,
            String::new(),
            model_id,
            transcript.to_string(),
            Some(system_prompt.to_string()),
            Some(json_schema),
            None,
            None,
        )
        .await
        .map_err(|e| anyhow!("Task generation request failed: {}", e))?;

        self.touch_activity();
        content.ok_or_else(|| anyhow!("LLM returned an empty response"))
    }
}

/// Extract a `.tar.gz` or `.zip` archive into `dest`.
fn extract_archive(archive: &Path, dest: &Path, is_zip: bool) -> Result<()> {
    if is_zip {
        let file = fs::File::open(archive)?;
        let mut zip = zip::ZipArchive::new(file)?;
        zip.extract(dest)?;
    } else {
        let file = fs::File::open(archive)?;
        let mut tar = tar::Archive::new(GzDecoder::new(file));
        tar.unpack(dest)?;
    }
    Ok(())
}

/// Recursively find a file named `name` under `dir`.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(path);
        }
    }
    None
}
