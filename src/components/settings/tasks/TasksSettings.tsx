import React from "react";
import { useTranslation } from "react-i18next";
import { SettingsGroup } from "@/components/ui";
import { TaskModelSelector } from "./TaskModelSelector";
import { TaskPromptsSettings } from "./TaskPromptsSettings";

/**
 * Settings panel for the "Create tasks from transcript" feature: pick the local
 * LLM model and edit the task-extraction prompt. Task generation itself is
 * triggered from the History view.
 */
export const TasksSettings: React.FC = () => {
  const { t } = useTranslation();

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <div className="mb-2">
        <h1 className="text-xl font-semibold mb-2">
          {t("settings.tasks.title")}
        </h1>
        <p className="text-sm text-text/60">
          {t("settings.tasks.description")}
        </p>
      </div>

      <SettingsGroup title={t("settings.tasks.model.title")}>
        <p className="text-sm text-text/60 px-1 pb-2">
          {t("settings.tasks.model.description")}
        </p>
        <TaskModelSelector />
      </SettingsGroup>

      <SettingsGroup title={t("settings.tasks.prompts.title")}>
        <TaskPromptsSettings />
      </SettingsGroup>
    </div>
  );
};
