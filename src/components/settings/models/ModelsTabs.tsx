import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { ModelsSettings as TranscriptionModels } from "./ModelsSettings";
import { TaskModelSelector } from "../tasks/TaskModelSelector";

type Tab = "transcription" | "task";
const TABS: Tab[] = ["transcription", "task"];

// "Models" section with two tabs: the transcription (voice) models and the
// local task/LLM model used for note summaries + action items.
export const ModelsSettings: React.FC = () => {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>("transcription");

  return (
    <div className="mx-auto w-full max-w-3xl">
      <div className="mb-4 flex w-fit gap-1 rounded-lg bg-mid-gray/10 p-1">
        {TABS.map((tb) => (
          <button
            key={tb}
            type="button"
            onClick={() => setTab(tb)}
            className={`rounded-md px-3 py-1.5 text-sm font-medium transition-colors ${
              tab === tb
                ? "bg-background text-text shadow-sm"
                : "text-mid-gray hover:text-text"
            }`}
          >
            {t(`settings.models.tabs.${tb}`)}
          </button>
        ))}
      </div>

      {tab === "transcription" ? (
        <TranscriptionModels />
      ) : (
        <div className="space-y-4">
          <div className="mb-2">
            <h1 className="mb-2 text-xl font-semibold">
              {t("settings.tasks.model.title")}
            </h1>
            <p className="text-sm text-text/60">
              {t("settings.tasks.model.description")}
            </p>
          </div>
          <TaskModelSelector />
        </div>
      )}
    </div>
  );
};

export default ModelsSettings;
