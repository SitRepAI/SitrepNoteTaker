// scripts/dev.ts — One command to start SitRep in development.
//
// Usage:
//   bun start                 # start the full desktop app (Rust + frontend)
//   bun start -- --debug      # any extra args are forwarded to `tauri dev`
//
// This wraps `bun run tauri dev` and removes the manual setup steps a fresh
// clone would otherwise hit:
//   1. Installs frontend deps if node_modules is missing (bun install).
//   2. Ensures the Silero VAD model exists (downloads it if absent).
//   3. Applies the macOS CMake 3.5 policy workaround so the native build of
//      whisper.cpp / onnxruntime doesn't fail with a CMake compatibility error.
//
// It is intentionally dependency-free (pure Bun) so `bun start` works on a
// clean checkout before anything else is set up.

import { existsSync } from "fs";
import { mkdir } from "fs/promises";
import { join, resolve } from "path";

const root = resolve(import.meta.dirname, "..");
const modelsDir = join(root, "src-tauri", "resources", "models");
const vadModel = join(modelsDir, "silero_vad_v4.onnx");
const VAD_MODEL_URL = "https://blob.handy.computer/silero_vad_v4.onnx";

function log(msg: string) {
  console.log(`\x1b[36m[sitrep]\x1b[0m ${msg}`);
}

// 1. Frontend dependencies ---------------------------------------------------
if (!existsSync(join(root, "node_modules"))) {
  log("Installing frontend dependencies (bun install)...");
  const r = Bun.spawnSync(["bun", "install"], {
    cwd: root,
    stdio: ["inherit", "inherit", "inherit"],
  });
  if (r.exitCode !== 0) {
    console.error("[sitrep] bun install failed.");
    process.exit(r.exitCode ?? 1);
  }
}

// 2. Silero VAD model --------------------------------------------------------
// Normally committed to the repo, but download as a fallback so a partial or
// LFS-less checkout still works.
if (!existsSync(vadModel)) {
  log(`VAD model missing — downloading from ${VAD_MODEL_URL} ...`);
  await mkdir(modelsDir, { recursive: true });
  const res = await fetch(VAD_MODEL_URL);
  if (!res.ok) {
    console.error(`[sitrep] Failed to download VAD model: HTTP ${res.status}`);
    process.exit(1);
  }
  await Bun.write(vadModel, res);
  log("VAD model downloaded.");
}

// 3. Launch the app ----------------------------------------------------------
const env = { ...process.env };
if (process.platform === "darwin" && !env.CMAKE_POLICY_VERSION_MINIMUM) {
  // whisper.cpp / onnxruntime ship old CMakeLists that newer CMake rejects.
  env.CMAKE_POLICY_VERSION_MINIMUM = "3.5";
}

// App CLI flags are passed to the binary after `--`. Force the window to show
// in dev (the start_hidden setting defaults to true → app would sit in the tray
// with no window). Skip if the caller asked for hidden/custom window behaviour.
const extraArgs = process.argv.slice(2);
const appArgs = [...extraArgs];
if (!appArgs.includes("--start-hidden") && !appArgs.includes("--show-window")) {
  appArgs.unshift("--show-window");
}
log(`Starting app: tauri dev -- -- ${appArgs.join(" ")}`);

// Two `--`: the first separates `tauri` args from `cargo run` args, the second
// separates `cargo run` args from the app binary's own args.
const child = Bun.spawn(
  ["bun", "run", "tauri", "dev", "--", "--", ...appArgs],
  {
    cwd: root,
    env,
    stdio: ["inherit", "inherit", "inherit"],
  },
);

// Forward Ctrl-C / termination to the child so the app shuts down cleanly.
const forward = (sig: NodeJS.Signals) => () =>
  child.kill(sig === "SIGINT" ? 2 : 15);
process.on("SIGINT", forward("SIGINT"));
process.on("SIGTERM", forward("SIGTERM"));

process.exit(await child.exited);
