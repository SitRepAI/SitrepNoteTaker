import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { commands, type ModelInfo } from "@/bindings";
import { useModelStore } from "@/stores/modelStore";

/**
 * Surfaces local LLM models (ModelKind::Llm) separately from voice models.
 *
 * Voice models live in `useModelStore` (backed by `getAvailableModels`, which
 * returns transcription models only). LLM models are fetched via
 * `getAvailableLlmModels` and kept in local state here. Download/cancel/delete
 * and the download-progress maps are reused from `useModelStore` because those
 * are keyed by model id and are engine-agnostic — only the model list and the
 * notion of "selected" differ (selected = `settings.tasks_llm_model_id`, not the
 * active transcription model).
 */
export function useLlmModels() {
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [loading, setLoading] = useState(true);

  const downloadingModels = useModelStore((s) => s.downloadingModels);
  const verifyingModels = useModelStore((s) => s.verifyingModels);
  const extractingModels = useModelStore((s) => s.extractingModels);
  const downloadProgress = useModelStore((s) => s.downloadProgress);
  const downloadStats = useModelStore((s) => s.downloadStats);
  const downloadModel = useModelStore((s) => s.downloadModel);
  const cancelDownload = useModelStore((s) => s.cancelDownload);
  const storeDeleteModel = useModelStore((s) => s.deleteModel);

  const refresh = useCallback(async () => {
    try {
      const result = await commands.getAvailableLlmModels();
      if (result.status === "ok") {
        setModels(result.data);
      }
    } finally {
      setLoading(false);
    }
  }, []);

  // Delete via the shared store (handles backend + active-model cleanup), then
  // refresh our LLM list since the store only reloads transcription models.
  const deleteModel = useCallback(
    async (modelId: string) => {
      const ok = await storeDeleteModel(modelId);
      await refresh();
      return ok;
    },
    [storeDeleteModel, refresh],
  );

  useEffect(() => {
    refresh();

    // The download pipeline events are global; re-fetch the LLM list whenever a
    // download/extraction/deletion completes so is_downloaded stays accurate.
    const unlisteners = [
      listen("model-download-complete", refresh),
      listen("model-extraction-completed", refresh),
      listen("model-download-cancelled", refresh),
      listen("model-deleted", refresh),
      listen("model-state-changed", refresh),
    ];
    return () => {
      unlisteners.forEach((p) => p.then((un) => un()));
    };
  }, [refresh]);

  return {
    models,
    loading,
    downloadingModels,
    verifyingModels,
    extractingModels,
    downloadProgress,
    downloadStats,
    downloadModel,
    cancelDownload,
    deleteModel,
    refresh,
  };
}
