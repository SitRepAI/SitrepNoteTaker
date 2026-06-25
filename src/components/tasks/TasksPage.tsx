import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckSquare, Trash2 } from "lucide-react";
import { commands, events } from "@/bindings";
import {
  NoteDetail,
  parseNoteTasks,
  priorityStyle,
  PRIORITY_RANK,
  relativeTime,
  type NoteEntry,
} from "../home/HomeDashboard";

// One action item paired with the note it belongs to.
interface AggregatedTask {
  key: string;
  note: NoteEntry;
  index: number;
  title: string;
  priority?: string | null;
  assignee?: string | null;
  done: boolean;
}

// Dedicated page listing every action item across the active profile's notes —
// both open and completed. Completed items are kept (struck through) instead of
// disappearing the moment they're checked off on the dashboard.
export const TasksPage: React.FC = () => {
  const { t, i18n } = useTranslation();
  const [notes, setNotes] = useState<NoteEntry[]>([]);
  const [selected, setSelected] = useState<NoteEntry | null>(null);

  const load = useCallback(async () => {
    const res = await commands.getNotes(null, 100);
    if (res.status !== "ok") return;
    const ns = res.data.entries as NoteEntry[];
    setNotes(ns);
    setSelected((cur) =>
      cur ? (ns.find((n) => n.id === cur.id) ?? cur) : cur,
    );
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    const un = events.historyUpdatePayload.listen(() => load());
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const { open, done } = useMemo(() => {
    const all: AggregatedTask[] = notes.flatMap((note) =>
      parseNoteTasks(note.tasks_json).map((task, index) => ({
        key: `${note.id}-${index}`,
        note,
        index,
        title: task.title,
        priority: task.priority,
        assignee: task.assignee,
        done: task.done ?? false,
      })),
    );
    const byPriority = (a: AggregatedTask, b: AggregatedTask) =>
      (PRIORITY_RANK[a.priority ?? "low"] ?? 2) -
      (PRIORITY_RANK[b.priority ?? "low"] ?? 2);
    return {
      open: all.filter((it) => !it.done).sort(byPriority),
      done: all.filter((it) => it.done).sort(byPriority),
    };
  }, [notes]);

  // Toggle / delete a single action item within its note and persist.
  const updateTask = async (
    item: AggregatedTask,
    change: "toggleDone" | "delete",
  ) => {
    const current = parseNoteTasks(item.note.tasks_json);
    const next =
      change === "delete"
        ? current.filter((_, i) => i !== item.index)
        : current.map((tk, i) =>
            i === item.index ? { ...tk, done: !tk.done } : tk,
          );
    await commands.setHistoryEntryTasks(item.note.id, JSON.stringify(next));
  };

  const Row: React.FC<{ item: AggregatedTask }> = ({ item }) => {
    const style = priorityStyle(item.priority);
    return (
      <div className="flex items-center gap-2 px-3 py-3 transition-colors hover:bg-mid-gray/5">
        <input
          type="checkbox"
          checked={item.done}
          onChange={() => updateTask(item, "toggleDone")}
          className="ms-1 cursor-pointer accent-logo-primary"
          title={t("home.detail.markDone")}
        />
        <button
          type="button"
          onClick={() => setSelected(item.note)}
          className="flex min-w-0 flex-1 items-center gap-3 text-start"
        >
          <span className={`h-8 w-1 shrink-0 rounded-full ${style.accent}`} />
          <div className="min-w-0 flex-1">
            <p
              className={`truncate text-sm font-medium ${
                item.done ? "text-mid-gray line-through" : ""
              }`}
            >
              {item.title}
            </p>
            <p className="truncate text-xs text-mid-gray">
              {item.note.title}
              <span className="mx-1.5">·</span>
              {relativeTime(item.note.timestamp, i18n.language)}
              {item.assignee && (
                <>
                  <span className="mx-1.5">·</span>
                  {item.assignee}
                </>
              )}
            </p>
          </div>
        </button>
        <button
          type="button"
          onClick={() => updateTask(item, "delete")}
          className="shrink-0 rounded p-1.5 text-mid-gray transition-colors hover:bg-red-500/10 hover:text-red-500"
          aria-label={t("home.detail.deleteTask")}
          title={t("home.detail.deleteTask")}
        >
          <Trash2 size={14} />
        </button>
      </div>
    );
  };

  return (
    <div className="mx-auto w-full max-w-3xl space-y-5">
      <h1 className="text-xl font-semibold">{t("tasksPage.title")}</h1>

      {open.length === 0 && done.length === 0 ? (
        <p className="text-sm text-mid-gray">{t("tasksPage.empty")}</p>
      ) : (
        <>
          <section>
            <h2 className="mb-2 flex items-center gap-2 text-xs font-semibold uppercase tracking-wide text-mid-gray">
              <CheckSquare size={13} />
              {t("tasksPage.open")} ({open.length})
            </h2>
            {open.length === 0 ? (
              <p className="text-sm text-mid-gray">{t("tasksPage.allDone")}</p>
            ) : (
              <div className="divide-y divide-mid-gray/15 overflow-hidden rounded-2xl border border-mid-gray/20 bg-background">
                {open.map((item) => (
                  <Row key={item.key} item={item} />
                ))}
              </div>
            )}
          </section>

          {done.length > 0 && (
            <section>
              <h2 className="mb-2 text-xs font-semibold uppercase tracking-wide text-mid-gray">
                {t("tasksPage.completed")} ({done.length})
              </h2>
              <div className="divide-y divide-mid-gray/15 overflow-hidden rounded-2xl border border-mid-gray/20 bg-background opacity-75">
                {done.map((item) => (
                  <Row key={item.key} item={item} />
                ))}
              </div>
            </section>
          )}
        </>
      )}

      {selected && (
        <NoteDetail note={selected} onClose={() => setSelected(null)} />
      )}
    </div>
  );
};

export default TasksPage;
