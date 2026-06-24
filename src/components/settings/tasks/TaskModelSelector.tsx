import React, { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ask } from "@tauri-apps/plugin-dialog";
import type { ModelCardStatus } from "@/components/onboarding";
import { ModelCard } from "@/components/onboarding";
import type { ModelInfo } from "@/bindings";
import { useLlmModels } from "@/hooks/useLlmModels";
import { useSettings } from "@/hooks/useSettings";

/**
 * Lets the user download and select the local LLM used for task extraction.
 * Mirrors the voice ModelsSettings card list, but "selected" is the persisted
 * `tasks_llm_model_id` setting rather than the active transcription model.
 */
export const TaskModelSelector: React.FC = () => {
  const { t } = useTranslation();
  const { getSetting, updateSetting } = useSettings();
  const {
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
  } = useLlmModels();

  const selectedId = getSetting("tasks_llm_model_id") || "";

  const getStatus = (model: ModelInfo): ModelCardStatus => {
    if (model.id in extractingModels) return "extracting";
    if (model.id in verifyingModels) return "verifying";
    if (model.id in downloadingModels) return "downloading";
    if (model.id === selectedId && model.is_downloaded) return "active";
    if (model.is_downloaded) return "available";
    return "downloadable";
  };

  const handleSelect = (modelId: string) => {
    const model = models.find((m) => m.id === modelId);
    if (!model?.is_downloaded) return; // can't select a model that isn't downloaded
    updateSetting("tasks_llm_model_id", modelId);
  };

  const handleDelete = async (modelId: string) => {
    const model = models.find((m) => m.id === modelId);
    const modelName = model?.name || modelId;
    const confirmed = await ask(
      t("settings.tasks.model.deleteConfirm", { modelName }),
      { title: t("settings.tasks.model.deleteTitle"), kind: "warning" },
    );
    if (confirmed) {
      try {
        await deleteModel(modelId);
      } catch (err) {
        console.error(`Failed to delete LLM model ${modelId}:`, err);
      }
    }
  };

  const { downloaded, available } = useMemo(() => {
    const dl: ModelInfo[] = [];
    const av: ModelInfo[] = [];
    for (const model of models) {
      if (
        model.is_downloaded ||
        model.id in downloadingModels ||
        model.id in extractingModels
      ) {
        dl.push(model);
      } else {
        av.push(model);
      }
    }
    dl.sort((a, b) => (a.id === selectedId ? -1 : b.id === selectedId ? 1 : 0));
    return { downloaded: dl, available: av };
  }, [models, downloadingModels, extractingModels, selectedId]);

  if (loading) {
    return (
      <div className="flex items-center justify-center py-8">
        <div className="w-6 h-6 border-2 border-logo-primary border-t-transparent rounded-full animate-spin" />
      </div>
    );
  }

  const renderCard = (model: ModelInfo) => (
    <ModelCard
      key={model.id}
      model={model}
      status={getStatus(model)}
      onSelect={handleSelect}
      onDownload={downloadModel}
      onDelete={handleDelete}
      onCancel={cancelDownload}
      downloadProgress={downloadProgress[model.id]?.percentage}
      downloadSpeed={downloadStats[model.id]?.speed}
      showRecommended={true}
    />
  );

  return (
    <div className="space-y-6">
      {downloaded.length > 0 && (
        <div className="space-y-3">
          <h2 className="text-sm font-medium text-text/60">
            {t("settings.tasks.model.yourModels")}
          </h2>
          {downloaded.map(renderCard)}
        </div>
      )}
      {available.length > 0 && (
        <div className="space-y-3">
          <h2 className="text-sm font-medium text-text/60">
            {t("settings.tasks.model.availableModels")}
          </h2>
          {available.map(renderCard)}
        </div>
      )}
    </div>
  );
};
