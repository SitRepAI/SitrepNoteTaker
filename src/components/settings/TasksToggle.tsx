import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface TasksToggleProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/**
 * Enables the "Tasks" feature and reveals its settings section in the sidebar.
 */
export const TasksToggle: React.FC<TasksToggleProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("tasks_enabled") || false;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(enabled) => updateSetting("tasks_enabled", enabled)}
        isUpdating={isUpdating("tasks_enabled")}
        label={t("settings.tasks.enable.label")}
        description={t("settings.tasks.enable.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
      />
    );
  },
);

TasksToggle.displayName = "TasksToggle";
