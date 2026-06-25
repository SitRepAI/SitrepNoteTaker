import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ask } from "@tauri-apps/plugin-dialog";
import {
  CheckSquare,
  ChevronDown,
  ChevronRight,
  FileText,
  ListTodo,
  NotebookPen,
  Radio,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import { commands, events, type HistoryEntry, type TaskItem } from "@/bindings";
import type { SectionProps } from "../Sidebar";
import { useSettings } from "@/hooks/useSettings";
import { ToggleSwitch } from "../ui/ToggleSwitch";

// A note recording is a history entry that has an AI summary (or, as a
// fallback when no LLM model is configured, the transcript stored as summary).
export type NoteEntry = HistoryEntry & { summary?: string | null };

// --- Helpers -----------------------------------------------------------------

export function parseNoteTasks(json: string | null): TaskItem[] {
  if (!json) return [];
  try {
    const value = JSON.parse(json);
    return Array.isArray(value) ? (value as TaskItem[]) : [];
  } catch {
    return [];
  }
}

export function relativeTime(tsSeconds: number, locale: string): string {
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const diffMs = tsSeconds * 1000 - Date.now();
  const mins = Math.round(diffMs / 60000);
  if (Math.abs(mins) < 60) return rtf.format(mins, "minute");
  const hrs = Math.round(mins / 60);
  if (Math.abs(hrs) < 24) return rtf.format(hrs, "hour");
  return rtf.format(Math.round(hrs / 24), "day");
}

export const PRIORITY_RANK: Record<string, number> = {
  high: 0,
  medium: 1,
  low: 2,
};

const PRIORITY_STYLES: Record<string, { accent: string; pill: string }> = {
  high: { accent: "bg-red-500", pill: "bg-red-500/15 text-red-500" },
  medium: {
    accent: "bg-amber-500",
    pill: "bg-amber-500/15 text-amber-600 dark:text-amber-400",
  },
  low: { accent: "bg-mid-gray", pill: "bg-mid-gray/30 text-mid-gray" },
};

export function priorityStyle(priority?: string | null) {
  return PRIORITY_STYLES[priority ?? "low"] ?? PRIORITY_STYLES.low;
}

// --- Primitives --------------------------------------------------------------

const StatTile: React.FC<{
  label: string;
  value: number;
  icon: React.ReactNode;
}> = ({ label, value, icon }) => (
  <div className="flex flex-col gap-1 bg-background border border-mid-gray/20 rounded-xl p-4">
    <span className="text-mid-gray">{icon}</span>
    <span className="text-2xl font-semibold leading-none">{value}</span>
    <span className="text-xs text-mid-gray truncate">{label}</span>
  </div>
);

const ActionButton: React.FC<{
  label: string;
  icon: React.ReactNode;
  onClick?: () => void;
  primary?: boolean;
}> = ({ label, icon, onClick, primary }) => (
  <button
    type="button"
    onClick={onClick}
    className={`flex items-center gap-2 rounded-xl px-4 py-2.5 text-sm font-medium transition-colors ${
      primary
        ? "bg-logo-primary text-logo-stroke hover:opacity-90"
        : "bg-background border border-mid-gray/20 text-text hover:border-logo-primary/60 hover:bg-mid-gray/5"
    }`}
  >
    {icon}
    {label}
  </button>
);

const DashboardCard: React.FC<{
  title: string;
  icon: React.ReactNode;
  count?: number;
  className?: string;
  children: React.ReactNode;
}> = ({ title, icon, count, className = "", children }) => (
  <section
    className={`flex flex-col bg-background border border-mid-gray/20 rounded-2xl overflow-hidden shadow-sm ${className}`}
  >
    <div className="flex items-center gap-2 px-4 py-3 border-b border-mid-gray/15">
      <span className="text-logo-primary">{icon}</span>
      <h2 className="text-sm font-semibold flex-1">{title}</h2>
      {count !== undefined && (
        <span className="text-xs font-medium text-mid-gray bg-mid-gray/15 rounded-full px-2 py-0.5">
          {count}
        </span>
      )}
    </div>
    <div className="divide-y divide-mid-gray/15">{children}</div>
  </section>
);

// --- Note detail modal -------------------------------------------------------

export const NoteDetail: React.FC<{ note: NoteEntry; onClose: () => void }> = ({
  note,
  onClose,
}) => {
  const { t, i18n } = useTranslation();
  const [tasks, setTasks] = useState<TaskItem[]>(() =>
    parseNoteTasks(note.tasks_json),
  );
  const [teammates, setTeammates] = useState<string[]>([]);
  const [showTranscript, setShowTranscript] = useState(false);

  useEffect(() => {
    setTasks(parseNoteTasks(note.tasks_json));
  }, [note.id, note.tasks_json]);

  useEffect(() => {
    commands.getAppSettings().then((res) => {
      if (res.status === "ok")
        setTeammates((res.data.teammates ?? []).map((tm) => tm.name));
    });
  }, []);

  const setAssignee = async (idx: number, assignee: string | null) => {
    const next = tasks.map((tk, i) => (i === idx ? { ...tk, assignee } : tk));
    setTasks(next);
    await commands.setHistoryEntryTasks(note.id, JSON.stringify(next));
  };

  const removeTask = async (idx: number) => {
    const next = tasks.filter((_, i) => i !== idx);
    setTasks(next);
    await commands.setHistoryEntryTasks(note.id, JSON.stringify(next));
  };

  const toggleDone = async (idx: number) => {
    const next = tasks.map((tk, i) =>
      i === idx ? { ...tk, done: !tk.done } : tk,
    );
    setTasks(next);
    await commands.setHistoryEntryTasks(note.id, JSON.stringify(next));
  };

  const deleteNote = async () => {
    const confirmed = await ask(t("home.detail.deleteNoteConfirm"), {
      title: t("home.detail.deleteNoteTitle"),
      kind: "warning",
    });
    if (!confirmed) return;
    await commands.deleteHistoryEntry(note.id);
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-mid-gray/20 bg-background shadow-xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-3 border-b border-mid-gray/15 px-5 py-3">
          <FileText size={16} className="shrink-0 text-logo-primary" />
          <div className="min-w-0 flex-1">
            <p className="truncate text-sm font-semibold">{note.title}</p>
            <p className="text-xs text-mid-gray">
              {relativeTime(note.timestamp, i18n.language)}
            </p>
          </div>
          <button
            type="button"
            onClick={deleteNote}
            className="rounded-lg p-1.5 text-mid-gray transition-colors hover:bg-red-500/10 hover:text-red-500"
            aria-label={t("home.detail.deleteNote")}
            title={t("home.detail.deleteNote")}
          >
            <Trash2 size={16} />
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-mid-gray transition-colors hover:bg-mid-gray/10 hover:text-text"
            aria-label={t("home.detail.close")}
          >
            <X size={16} />
          </button>
        </div>

        <div className="space-y-5 overflow-y-auto px-5 py-4">
          {note.summary && (
            <div>
              <h3 className="mb-1.5 text-xs font-semibold uppercase tracking-wide text-mid-gray">
                {t("home.detail.summary")}
              </h3>
              <p className="rounded-xl bg-mid-gray/5 px-4 py-3 text-sm leading-relaxed">
                {note.summary}
              </p>
            </div>
          )}

          <div>
            <h3 className="mb-1.5 text-xs font-semibold uppercase tracking-wide text-mid-gray">
              {t("home.detail.actions")}
            </h3>
            {tasks.length === 0 ? (
              <p className="text-sm text-mid-gray">
                {t("home.detail.noActions")}
              </p>
            ) : (
              <div className="overflow-hidden rounded-xl border border-mid-gray/20">
                <table className="w-full text-start text-sm">
                  <thead>
                    <tr className="border-b border-mid-gray/15 bg-mid-gray/5 text-xs uppercase tracking-wide text-mid-gray">
                      <th className="w-8 px-2 py-2" />
                      <th className="px-3 py-2 text-start font-medium">
                        {t("home.detail.colTask")}
                      </th>
                      <th className="w-24 px-3 py-2 text-start font-medium">
                        {t("home.detail.colPriority")}
                      </th>
                      <th className="w-32 px-3 py-2 text-start font-medium">
                        {t("home.detail.colAssignee")}
                      </th>
                      <th className="w-8 px-2 py-2" />
                    </tr>
                  </thead>
                  <tbody>
                    {tasks.map((task, i) => {
                      const style = priorityStyle(task.priority);
                      return (
                        <tr
                          key={i}
                          className="border-b border-mid-gray/10 last:border-0 align-top"
                        >
                          <td className="px-2 py-2.5 text-center align-top">
                            <input
                              type="checkbox"
                              checked={task.done ?? false}
                              onChange={() => toggleDone(i)}
                              className="mt-0.5 cursor-pointer accent-logo-primary"
                            />
                          </td>
                          <td className="px-3 py-2">
                            <span
                              className={`font-medium ${task.done ? "text-mid-gray line-through" : ""}`}
                            >
                              {task.title}
                            </span>
                            {task.description && (
                              <span className="mt-0.5 block text-xs text-mid-gray">
                                {task.description}
                              </span>
                            )}
                          </td>
                          <td className="px-3 py-2">
                            {task.priority && (
                              <span
                                className={`rounded px-1.5 py-0.5 text-[10px] uppercase tracking-wide ${style.pill}`}
                              >
                                {task.priority}
                              </span>
                            )}
                          </td>
                          <td className="px-3 py-2">
                            <select
                              value={task.assignee ?? ""}
                              onChange={(e) =>
                                setAssignee(i, e.target.value || null)
                              }
                              className="w-full rounded border border-mid-gray/30 bg-transparent px-1.5 py-1 text-xs"
                            >
                              <option value="">
                                {t("home.detail.unassigned")}
                              </option>
                              {teammates.map((name) => (
                                <option key={name} value={name}>
                                  {name}
                                </option>
                              ))}
                              {task.assignee &&
                                !teammates.includes(task.assignee) && (
                                  <option value={task.assignee}>
                                    {task.assignee}
                                  </option>
                                )}
                            </select>
                          </td>
                          <td className="px-2 py-2 text-center">
                            <button
                              type="button"
                              onClick={() => removeTask(i)}
                              className="rounded p-1 text-mid-gray transition-colors hover:bg-red-500/10 hover:text-red-500"
                              aria-label={t("home.detail.deleteTask")}
                              title={t("home.detail.deleteTask")}
                            >
                              <Trash2 size={13} />
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </div>

          <div>
            <button
              type="button"
              onClick={() => setShowTranscript((s) => !s)}
              className="flex items-center gap-1 text-xs font-semibold uppercase tracking-wide text-mid-gray transition-colors hover:text-text"
            >
              {showTranscript ? (
                <ChevronDown size={13} />
              ) : (
                <ChevronRight size={13} />
              )}
              {t("home.detail.transcript")}
            </button>
            {showTranscript && (
              <p className="mt-1.5 whitespace-pre-wrap text-sm leading-relaxed text-mid-gray">
                {note.transcription_text}
              </p>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

// --- Dashboard ---------------------------------------------------------------

function getGreetingKey(): "morning" | "afternoon" | "evening" {
  const hour = new Date().getHours();
  if (hour < 12) return "morning";
  if (hour < 18) return "afternoon";
  return "evening";
}

export const HomeDashboard: React.FC<SectionProps> = ({ onNavigate }) => {
  const { t, i18n } = useTranslation();
  const { getSetting, updateSetting, isUpdating } = useSettings();
  const listening = (getSetting("wake_word_enabled") as boolean) ?? false;

  const greeting = t(`home.greeting.${getGreetingKey()}`);
  const today = new Intl.DateTimeFormat(i18n.language, {
    weekday: "long",
    month: "long",
    day: "numeric",
  }).format(new Date());

  const [notes, setNotes] = useState<NoteEntry[]>([]);
  const [selected, setSelected] = useState<NoteEntry | null>(null);

  const loadNotes = useCallback(async () => {
    const res = await commands.getNotes(null, 30);
    if (res.status !== "ok") return;
    const ns = res.data.entries as NoteEntry[];
    setNotes(ns);
    // Keep the open detail in sync with refreshed data (e.g. tasks generated).
    setSelected((cur) =>
      cur ? (ns.find((n) => n.id === cur.id) ?? cur) : cur,
    );
  }, []);

  useEffect(() => {
    loadNotes();
  }, [loadNotes]);

  useEffect(() => {
    const unlisten = events.historyUpdatePayload.listen(() => loadNotes());
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [loadNotes]);

  // Flatten action items across notes, priority-sorted.
  const actionItems = useMemo(() => {
    const items = notes.flatMap((note) =>
      parseNoteTasks(note.tasks_json)
        .map((task, index) => ({
          key: `${note.id}-${index}`,
          task,
          note,
          index,
        }))
        // Only open items belong on the dashboard.
        .filter(({ task }) => !task.done),
    );
    items.sort(
      (a, b) =>
        (PRIORITY_RANK[a.task.priority ?? "low"] ?? 2) -
        (PRIORITY_RANK[b.task.priority ?? "low"] ?? 2),
    );
    return items;
  }, [notes]);

  const deleteNote = async (id: number) => {
    const confirmed = await ask(t("home.detail.deleteNoteConfirm"), {
      title: t("home.detail.deleteNoteTitle"),
      kind: "warning",
    });
    if (confirmed) await commands.deleteHistoryEntry(id);
  };

  // Update a single action item within its note (by index) and persist.
  const updateNoteTask = async (
    note: NoteEntry,
    index: number,
    change: "toggleDone" | "delete",
  ) => {
    const current = parseNoteTasks(note.tasks_json);
    const next =
      change === "delete"
        ? current.filter((_, i) => i !== index)
        : current.map((tk, i) =>
            i === index ? { ...tk, done: !tk.done } : tk,
          );
    await commands.setHistoryEntryTasks(note.id, JSON.stringify(next));
  };

  const startNote = () => {
    commands.triggerBinding("transcribe_note");
  };

  return (
    <div className="w-full max-w-6xl mx-auto space-y-5">
      {/* Hero */}
      <header className="relative overflow-hidden rounded-2xl border border-mid-gray/20 bg-linear-to-br from-logo-primary/25 via-logo-primary/5 to-transparent px-6 py-7">
        <div
          aria-hidden
          className="pointer-events-none absolute -top-12 -inset-e-10 h-40 w-40 rounded-full bg-logo-primary/20 blur-3xl"
        />
        <div className="relative flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-start gap-3">
            <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-logo-primary/30 text-logo-stroke">
              <Sun size={22} />
            </span>
            <div className="min-w-0">
              <p className="text-xs font-medium uppercase tracking-wide text-mid-gray">
                {today}
              </p>
              <h1 className="text-3xl font-semibold leading-tight">
                {greeting}
              </h1>
              <p className="mt-1 text-sm text-mid-gray">{t("home.subtitle")}</p>
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            <ActionButton
              label={t("home.actions.meeting")}
              icon={<Radio size={16} />}
              onClick={() => onNavigate?.("meeting")}
              primary
            />
            <ActionButton
              label={t("home.actions.note")}
              icon={<NotebookPen size={16} />}
              onClick={startNote}
            />
          </div>
        </div>

        {/* Background listening (wake word) toggle */}
        <div className="relative mt-4 rounded-xl border border-mid-gray/20 bg-background/60 px-4 py-2.5">
          <ToggleSwitch
            checked={listening}
            onChange={(value) => updateSetting("wake_word_enabled", value)}
            isUpdating={isUpdating("wake_word_enabled")}
            label={t("home.listening.label")}
            description={t("home.listening.description")}
            descriptionMode="inline"
            grouped
          />
        </div>
      </header>

      {/* Quick stats */}
      <div className="grid grid-cols-2 gap-4">
        <StatTile
          label={t("home.stats.notes")}
          value={notes.length}
          icon={<FileText size={18} />}
        />
        <StatTile
          label={t("home.stats.actionItems")}
          value={actionItems.length}
          icon={<CheckSquare size={18} />}
        />
      </div>

      {/* Main grid */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        {/* Action items */}
        <DashboardCard
          title={t("home.actionItems.title")}
          icon={<ListTodo size={16} />}
          count={actionItems.length}
          className="lg:col-span-1"
        >
          {actionItems.length === 0 ? (
            <button
              type="button"
              onClick={() => onNavigate?.("actionItems")}
              className="block w-full px-4 py-6 text-start text-sm text-mid-gray transition-colors hover:bg-mid-gray/5"
            >
              {t("home.actionItems.empty")}
            </button>
          ) : (
            <>
              {actionItems.slice(0, 12).map(({ key, task, note, index }) => {
                const style = priorityStyle(task.priority);
                return (
                  <div
                    key={key}
                    className="flex items-center gap-2 px-3 py-3 transition-colors hover:bg-mid-gray/5"
                  >
                    <input
                      type="checkbox"
                      checked={task.done ?? false}
                      onChange={() => updateNoteTask(note, index, "toggleDone")}
                      className="ms-1 cursor-pointer accent-logo-primary"
                      title={t("home.detail.markDone")}
                    />
                    <button
                      type="button"
                      onClick={() => setSelected(note)}
                      className="flex min-w-0 flex-1 items-center gap-3 text-start"
                    >
                      <span
                        className={`h-8 w-1 shrink-0 rounded-full ${style.accent}`}
                      />
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-medium">
                          {task.title}
                        </p>
                        <p className="truncate text-xs text-mid-gray">
                          {note.title}
                        </p>
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={() => updateNoteTask(note, index, "delete")}
                      className="shrink-0 rounded p-1.5 text-mid-gray transition-colors hover:bg-red-500/10 hover:text-red-500"
                      aria-label={t("home.detail.deleteTask")}
                      title={t("home.detail.deleteTask")}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                );
              })}
              <button
                type="button"
                onClick={() => onNavigate?.("actionItems")}
                className="block w-full px-4 py-2.5 text-center text-xs font-medium text-logo-stroke transition-colors hover:bg-mid-gray/5 dark:text-logo-primary"
              >
                {t("home.actionItems.viewAll")}
              </button>
            </>
          )}
        </DashboardCard>

        {/* Recent notes */}
        <DashboardCard
          title={t("home.notes.title")}
          icon={<FileText size={16} />}
          count={notes.length}
          className="lg:col-span-2"
        >
          {notes.length === 0 ? (
            <div className="px-4 py-6 text-sm text-mid-gray">
              {t("home.notes.empty")}
            </div>
          ) : (
            <div className="divide-y divide-mid-gray/15">
              {notes.slice(0, 5).map((note) => {
                const taskCount = parseNoteTasks(note.tasks_json).length;
                return (
                  <div key={note.id} className="relative">
                    <button
                      type="button"
                      onClick={() => setSelected(note)}
                      className="block w-full px-4 py-3 pe-10 text-start transition-colors hover:bg-mid-gray/5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <p className="truncate text-sm font-medium">
                          {note.title}
                        </p>
                        <span className="shrink-0 text-xs text-mid-gray">
                          {relativeTime(note.timestamp, i18n.language)}
                        </span>
                      </div>
                      <p className="mt-1 line-clamp-2 text-xs text-mid-gray">
                        {note.summary}
                      </p>
                      {taskCount > 0 && (
                        <span className="mt-2 inline-flex items-center gap-1 rounded-full bg-logo-primary/10 px-2 py-0.5 text-[11px] text-logo-stroke dark:text-logo-primary">
                          <ListTodo size={11} />
                          {taskCount}
                        </span>
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={() => deleteNote(note.id)}
                      className="absolute end-2 top-2 rounded-lg p-1.5 text-mid-gray transition-colors hover:bg-red-500/10 hover:text-red-500"
                      aria-label={t("home.detail.deleteNote")}
                      title={t("home.detail.deleteNote")}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                );
              })}
              <button
                type="button"
                onClick={() => onNavigate?.("notes")}
                className="block w-full px-4 py-2.5 text-center text-xs font-medium text-logo-stroke transition-colors hover:bg-mid-gray/5 dark:text-logo-primary"
              >
                {t("home.notes.viewAll")}
              </button>
            </div>
          )}
        </DashboardCard>
      </div>

      {selected && (
        <NoteDetail note={selected} onClose={() => setSelected(null)} />
      )}
    </div>
  );
};

export default HomeDashboard;
