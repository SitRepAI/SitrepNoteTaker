import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ask } from "@tauri-apps/plugin-dialog";
import { ListTodo, Trash2 } from "lucide-react";
import { commands, events } from "@/bindings";
import {
  NoteDetail,
  parseNoteTasks,
  relativeTime,
  type NoteEntry,
} from "../home/HomeDashboard";

const PAGE = 20;

// Dedicated, paginated list of all notes for the active profile.
export const NotesPage: React.FC = () => {
  const { t, i18n } = useTranslation();
  const [notes, setNotes] = useState<NoteEntry[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<NoteEntry | null>(null);

  const loadFirst = useCallback(async () => {
    const res = await commands.getNotes(null, PAGE);
    if (res.status === "ok") {
      setNotes(res.data.entries as NoteEntry[]);
      setHasMore(res.data.has_more);
    }
  }, []);

  useEffect(() => {
    loadFirst();
  }, [loadFirst]);

  useEffect(() => {
    const un = events.historyUpdatePayload.listen(() => loadFirst());
    return () => {
      un.then((f) => f());
    };
  }, [loadFirst]);

  const deleteNote = async (id: number) => {
    const confirmed = await ask(t("home.detail.deleteNoteConfirm"), {
      title: t("home.detail.deleteNoteTitle"),
      kind: "warning",
    });
    if (confirmed) await commands.deleteHistoryEntry(id);
  };

  const loadMore = async () => {
    if (notes.length === 0) return;
    setLoading(true);
    const cursor = notes[notes.length - 1].id;
    const res = await commands.getNotes(cursor, PAGE);
    if (res.status === "ok") {
      setNotes((cur) => [...cur, ...(res.data.entries as NoteEntry[])]);
      setHasMore(res.data.has_more);
    }
    setLoading(false);
  };

  return (
    <div className="mx-auto w-full max-w-3xl space-y-4">
      <h1 className="text-xl font-semibold">{t("notes.title")}</h1>

      {notes.length === 0 ? (
        <p className="text-sm text-mid-gray">{t("home.notes.empty")}</p>
      ) : (
        <div className="divide-y divide-mid-gray/15 overflow-hidden rounded-2xl border border-mid-gray/20 bg-background">
          {notes.map((note) => {
            const taskCount = parseNoteTasks(note.tasks_json).length;
            return (
              <div key={note.id} className="relative">
                <button
                  type="button"
                  onClick={() => setSelected(note)}
                  className="block w-full px-4 py-3 pe-10 text-start transition-colors hover:bg-mid-gray/5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <p className="truncate text-sm font-medium">{note.title}</p>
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
        </div>
      )}

      {hasMore && (
        <div className="flex justify-center">
          <button
            type="button"
            onClick={loadMore}
            disabled={loading}
            className="rounded-xl border border-mid-gray/20 px-4 py-2 text-sm transition-colors hover:bg-mid-gray/5 disabled:opacity-50"
          >
            {t("notes.loadMore")}
          </button>
        </div>
      )}

      {selected && (
        <NoteDetail note={selected} onClose={() => setSelected(null)} />
      )}
    </div>
  );
};

export default NotesPage;
