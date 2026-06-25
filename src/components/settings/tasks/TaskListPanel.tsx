import React, { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, Copy, ListTodo, Sparkles, User } from "lucide-react";
import { toast } from "sonner";
import { commands, type HistoryEntry, type TaskItem } from "@/bindings";
import { Button } from "../../ui/Button";
import { Alert } from "../../ui/Alert";
import { useSettings } from "@/hooks/useSettings";

function parseStoredTasks(json: string | null): TaskItem[] {
  if (!json) return [];
  try {
    const parsed = JSON.parse(json);
    return Array.isArray(parsed) ? (parsed as TaskItem[]) : [];
  } catch {
    return [];
  }
}

function tasksToMarkdown(tasks: TaskItem[]): string {
  return tasks
    .map((task) => {
      const priority = task.priority ? ` _(${task.priority})_` : "";
      const desc = task.description ? ` — ${task.description}` : "";
      return `- [ ] ${task.title}${priority}${desc}`;
    })
    .join("\n");
}

const priorityClass: Record<string, string> = {
  high: "bg-red-500/15 text-red-500",
  medium: "bg-amber-500/15 text-amber-600",
  low: "bg-mid-gray/20 text-text/60",
};

/**
 * Renders (and generates) the task list for a single history entry. Owns the
 * "Generate tasks" trigger, the local LLM call, persistence, and copy actions.
 */
export const TaskListPanel: React.FC<{ entry: HistoryEntry }> = ({ entry }) => {
  const { t } = useTranslation();
  const { getSetting } = useSettings();
  const modelId = getSetting("tasks_llm_model_id") || "";

  const storedTasks = useMemo(
    () => parseStoredTasks(entry.tasks_json),
    [entry.tasks_json],
  );
  const [tasks, setTasks] = useState<TaskItem[]>(storedTasks);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copiedAll, setCopiedAll] = useState(false);

  // Keep local state in sync when the persisted tasks change (e.g. after the
  // history-update event re-renders this entry).
  useEffect(() => {
    setTasks(storedTasks);
  }, [storedTasks]);

  const hasTranscription = entry.transcription_text.trim().length > 0;
  const hasTasks = tasks.length > 0;

  const handleGenerate = async () => {
    if (!modelId) {
      setError(t("settings.tasks.list.noModel"));
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const result = await commands.generateTasksFromTranscript(
        entry.transcription_text,
        null,
        modelId,
      );
      if (result.status === "ok") {
        setTasks(result.data);
        // Persist; the resulting history-update event will refresh this entry.
        await commands.setHistoryEntryTasks(
          entry.id,
          JSON.stringify(result.data),
        );
      } else {
        setError(result.error);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleCopyAll = async () => {
    try {
      await navigator.clipboard.writeText(tasksToMarkdown(tasks));
      setCopiedAll(true);
      setTimeout(() => setCopiedAll(false), 2000);
    } catch {
      toast.error(t("settings.tasks.list.copyError"));
    }
  };

  if (!hasTranscription) return null;

  return (
    <div className="rounded-md border border-mid-gray/20 bg-mid-gray/5 p-3 space-y-3">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-sm font-medium text-text/70">
          <ListTodo width={15} height={15} />
          {t("settings.tasks.list.heading")}
        </div>
        <div className="flex items-center gap-2">
          {hasTasks && (
            <Button onClick={handleCopyAll} variant="secondary" size="sm">
              {copiedAll ? (
                <Check width={14} height={14} />
              ) : (
                <Copy width={14} height={14} />
              )}
              <span className="ml-1">
                {copiedAll
                  ? t("settings.tasks.list.copied")
                  : t("settings.tasks.list.copyAll")}
              </span>
            </Button>
          )}
          <Button
            onClick={handleGenerate}
            variant="primary"
            size="sm"
            disabled={loading}
          >
            <Sparkles width={14} height={14} />
            <span className="ml-1">
              {loading
                ? t("settings.tasks.list.generating")
                : hasTasks
                  ? t("settings.tasks.list.regenerate")
                  : t("settings.tasks.list.generate")}
            </span>
          </Button>
        </div>
      </div>

      {error && (
        <Alert variant="error" contained>
          {error}
        </Alert>
      )}

      {!loading && !error && !hasTasks && (
        <p className="text-sm text-text/40">{t("settings.tasks.list.empty")}</p>
      )}

      {hasTasks && (
        <ul className="space-y-2">
          {tasks.map((task, idx) => (
            <li
              key={idx}
              className="flex items-start gap-2 text-sm select-text"
            >
              <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-logo-primary/70" />
              <div className="flex-1">
                <div className="flex items-center gap-2">
                  <span className="font-medium text-text/90">{task.title}</span>
                  {task.priority && (
                    <span
                      className={`px-1.5 py-0.5 rounded text-[10px] uppercase tracking-wide ${
                        priorityClass[task.priority.toLowerCase()] ||
                        priorityClass.low
                      }`}
                    >
                      {task.priority}
                    </span>
                  )}
                  {task.assignee && (
                    <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[10px] bg-logo-primary/10 text-logo-stroke dark:text-logo-primary">
                      <User size={10} />
                      {task.assignee}
                    </span>
                  )}
                </div>
                {task.description && (
                  <p className="text-text/60 mt-0.5 whitespace-pre-wrap break-words">
                    {task.description}
                  </p>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};
