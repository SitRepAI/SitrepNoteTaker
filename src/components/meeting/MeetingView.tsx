import { listen } from "@tauri-apps/api/event";
import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2, Radio, Square, TriangleAlert } from "lucide-react";
import { commands, type MeetingOverlayCorner } from "@/bindings";
import type { SectionProps } from "../Sidebar";

// Meeting recording records without pasting and, on stop, produces a note with
// an AI summary + action items. It uses the dedicated "transcribe_meeting"
// binding so it shows the floating corner badge instead of the dictation halo.
const NOTE_BINDING = "transcribe_meeting";
const LONG_WARN_SECONDS = 30 * 60;

const CORNERS = [
  "top-left",
  "top-right",
  "bottom-left",
  "bottom-right",
] as const;

function formatElapsed(total: number): string {
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = m.toString().padStart(2, "0");
  const ss = s.toString().padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export const MeetingView: React.FC<SectionProps> = ({ onNavigate }) => {
  const { t } = useTranslation();
  const [recording, setRecording] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [caption, setCaption] = useState("");
  const [busy, setBusy] = useState(false);
  const [processing, setProcessing] = useState(false);
  const [corner, setCorner] = useState<MeetingOverlayCorner>("top-right");

  // Sync with whatever the backend is currently doing + load the corner pref.
  useEffect(() => {
    commands
      .isRecording()
      .then(setRecording)
      .catch(() => {});
    commands.getAppSettings().then((res) => {
      if (res.status === "ok")
        setCorner(res.data.meeting_overlay_corner ?? "top-right");
    });
  }, []);

  const chooseCorner = async (c: MeetingOverlayCorner) => {
    setCorner(c);
    await commands.setMeetingOverlayCorner(c);
  };

  // Elapsed timer while recording.
  useEffect(() => {
    if (!recording) return;
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [recording]);

  // Live transcript preview.
  useEffect(() => {
    const un = listen<{ text: string }>("partial-transcript", (e) => {
      setCaption(e.payload?.text ?? "");
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  // When the note has been summarized + saved, jump to the dashboard to see it.
  useEffect(() => {
    const un = listen("note-saved", () => {
      setProcessing(false);
      onNavigate?.("home");
    });
    return () => {
      un.then((f) => f());
    };
  }, [onNavigate]);

  // Safety net: if the note pipeline never emits "note-saved" (e.g. the meeting
  // had no audio), don't hang on the processing spinner forever.
  useEffect(() => {
    if (!processing) return;
    const id = setTimeout(() => {
      setProcessing(false);
      onNavigate?.("home");
    }, 90000);
    return () => clearTimeout(id);
  }, [processing, onNavigate]);

  const start = useCallback(async () => {
    setBusy(true);
    setElapsed(0);
    setCaption("");
    await commands.triggerBinding(NOTE_BINDING);
    setRecording(true);
    setBusy(false);
  }, []);

  const stop = useCallback(async () => {
    setBusy(true);
    await commands.triggerBinding(NOTE_BINDING);
    setRecording(false);
    setProcessing(true);
    setBusy(false);
  }, []);

  return (
    <div className="w-full max-w-3xl mx-auto">
      <div className="flex flex-col items-center gap-6 rounded-2xl border border-mid-gray/20 bg-background px-6 py-10 text-center shadow-sm">
        <div className="flex flex-col items-center gap-2">
          <span
            className={`relative flex h-16 w-16 items-center justify-center rounded-full ${
              recording
                ? "bg-red-500/15 text-red-500"
                : "bg-logo-primary/15 text-logo-primary"
            }`}
          >
            {recording && (
              <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-red-500/30" />
            )}
            <Radio size={28} className="relative" />
          </span>
          <h1 className="text-2xl font-semibold">{t("meeting.title")}</h1>
          <p className="max-w-md text-sm text-mid-gray">
            {t("meeting.subtitle")}
          </p>
        </div>

        {recording ? (
          <>
            <div className="text-4xl font-semibold tabular-nums">
              {formatElapsed(elapsed)}
            </div>
            <div className="min-h-[3.5rem] w-full max-w-xl rounded-xl bg-mid-gray/5 px-4 py-3 text-sm text-mid-gray">
              {caption || t("meeting.listening")}
            </div>
            {elapsed >= LONG_WARN_SECONDS && (
              <p className="flex items-center gap-1.5 text-xs text-amber-600 dark:text-amber-400">
                <TriangleAlert size={14} />
                {t("meeting.longWarning")}
              </p>
            )}
            <button
              type="button"
              onClick={stop}
              disabled={busy}
              className="flex items-center gap-2 rounded-xl bg-red-500 px-5 py-2.5 text-sm font-medium text-white transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Square size={16} />
              {t("meeting.stop")}
            </button>
          </>
        ) : processing ? (
          <div className="flex items-center gap-2 text-sm text-mid-gray">
            <Loader2 size={18} className="animate-spin" />
            {t("meeting.processing")}
          </div>
        ) : (
          <>
            <button
              type="button"
              onClick={start}
              disabled={busy}
              className="flex items-center gap-2 rounded-xl bg-logo-primary px-5 py-2.5 text-sm font-medium text-logo-stroke transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Radio size={16} />
              {t("meeting.start")}
            </button>
            <p className="max-w-md text-xs text-mid-gray">
              {t("meeting.hint")}
            </p>

            <div className="flex flex-col items-center gap-2 pt-2">
              <span className="text-xs font-medium text-mid-gray">
                {t("meeting.cornerLabel")}
              </span>
              <div className="grid grid-cols-2 gap-1.5">
                {CORNERS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    onClick={() => chooseCorner(c)}
                    className={`rounded-lg border px-3 py-1.5 text-xs transition-colors ${
                      corner === c
                        ? "border-logo-primary bg-logo-primary/10 text-logo-stroke dark:text-logo-primary"
                        : "border-mid-gray/30 text-mid-gray hover:border-logo-primary/60"
                    }`}
                  >
                    {t(`meeting.corners.${c}`)}
                  </button>
                ))}
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
};

export default MeetingView;
