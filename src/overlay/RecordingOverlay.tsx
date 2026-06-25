import { listen } from "@tauri-apps/api/event";
import React, { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Globe, Square } from "lucide-react";
import {
  MicrophoneIcon,
  TranscriptionIcon,
  CancelIcon,
} from "../components/icons";
import "./RecordingOverlay.css";
import { commands } from "@/bindings";
import type { OverlayPosition } from "@/bindings";
import i18n, { syncLanguageFromSettings } from "@/i18n";
import { getLanguageDirection } from "@/lib/utils/rtl";

type OverlayState = "recording" | "transcribing" | "processing" | "meeting";

const RecordingOverlay: React.FC = () => {
  const { t } = useTranslation();
  const [isVisible, setIsVisible] = useState(false);
  const [state, setState] = useState<OverlayState>("recording");
  const [levels, setLevels] = useState<number[]>(Array(16).fill(0));
  const [caption, setCaption] = useState("");
  const [overlayPosition, setOverlayPosition] =
    useState<OverlayPosition>("bottom");
  const smoothedLevelsRef = useRef<number[]>(Array(16).fill(0));
  const direction = getLanguageDirection(i18n.language);

  useEffect(() => {
    const setupEventListeners = async () => {
      // Listen for show-overlay event from Rust
      const unlistenShow = await listen("show-overlay", async (event) => {
        // Sync language from settings each time overlay is shown
        await syncLanguageFromSettings();
        // Read the configured overlay position so we can place the caption on
        // the screen-interior side (above a bottom pill, below a top pill).
        const settings = await commands.getAppSettings();
        if (settings.status === "ok") {
          setOverlayPosition(settings.data.overlay_position ?? "bottom");
        }
        const overlayState = event.payload as OverlayState;
        setState(overlayState);
        // Captions only make sense while actively recording.
        if (overlayState !== "recording") setCaption("");
        setIsVisible(true);
      });

      // Listen for hide-overlay event from Rust
      const unlistenHide = await listen("hide-overlay", () => {
        setIsVisible(false);
        setCaption("");
      });

      // Listen for mic-level updates
      const unlistenLevel = await listen<number[]>("mic-level", (event) => {
        const newLevels = event.payload as number[];

        // Apply smoothing to reduce jitter
        const smoothed = smoothedLevelsRef.current.map((prev, i) => {
          const target = newLevels[i] || 0;
          return prev * 0.7 + target * 0.3; // Smooth transition
        });

        smoothedLevelsRef.current = smoothed;
        setLevels(smoothed.slice(0, 9));
      });

      // Listen for live transcription preview text
      const unlistenPartial = await listen<{ text: string }>(
        "partial-transcript",
        (event) => {
          setCaption(event.payload?.text ?? "");
        },
      );

      // Cleanup function
      return () => {
        unlistenShow();
        unlistenHide();
        unlistenLevel();
        unlistenPartial();
      };
    };

    setupEventListeners();
  }, []);

  const getIcon = () => {
    if (state === "recording") {
      return <MicrophoneIcon width={56} height={56} />;
    } else {
      return <TranscriptionIcon width={56} height={56} />;
    }
  };

  const pill = (
    <div className="recording-overlay">
      <div className="overlay-left">{getIcon()}</div>

      <div className="overlay-middle">
        {state === "recording" && (
          <div className="bars-container">
            {levels.map((v, i) => (
              <div
                key={i}
                className="bar"
                style={{
                  height: `${Math.min(54, 10 + Math.pow(v, 0.7) * 44)}px`, // Cap at 54px max height
                  transition: "height 60ms ease-out, opacity 120ms ease-out",
                  opacity: Math.max(0.2, v * 1.7), // Minimum opacity for visibility
                }}
              />
            ))}
          </div>
        )}
        {state === "transcribing" && (
          <div className="transcribing-text">{t("overlay.transcribing")}</div>
        )}
        {state === "processing" && (
          <div className="transcribing-text">{t("overlay.processing")}</div>
        )}
      </div>

      <div className="overlay-right">
        {state === "recording" && (
          <div
            className="cancel-button"
            onClick={() => {
              commands.cancelOperation();
            }}
          >
            <CancelIcon width={44} height={44} />
          </div>
        )}
      </div>
    </div>
  );

  const showCaption =
    (state === "recording" || state === "transcribing") &&
    caption.trim().length > 0;
  const captionEl = showCaption ? (
    <div className="overlay-caption">
      <span className="overlay-caption-text">{caption}</span>
    </div>
  ) : null;

  const positionClass = overlayPosition === "top" ? "pos-top" : "pos-bottom";

  // Meeting mode: a small globe badge with a Stop button, filling the corner
  // window that Rust positions for us.
  if (state === "meeting") {
    return (
      <div
        dir={direction}
        className={`overlay-root ${isVisible ? "fade-in" : ""}`}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 10,
            width: "100%",
            height: "100%",
            padding: "0 12px",
            boxSizing: "border-box",
            background: "rgba(18,18,20,0.92)",
            borderRadius: 14,
            color: "#fff",
          }}
        >
          <Globe size={22} style={{ color: "#7cc4ff", flex: "0 0 auto" }} />
          <span style={{ flex: 1, fontSize: 13, fontWeight: 600 }}>
            {t("overlay.meeting")}
          </span>
          <button
            type="button"
            onClick={() => commands.triggerBinding("transcribe_meeting")}
            title={t("overlay.stop")}
            aria-label={t("overlay.stop")}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              width: 30,
              height: 30,
              borderRadius: 9,
              background: "#e5484d",
              color: "#fff",
              border: "none",
              cursor: "pointer",
            }}
          >
            <Square size={13} fill="#fff" />
          </button>
        </div>
      </div>
    );
  }

  return (
    <div
      dir={direction}
      className={`overlay-root ${positionClass} ${isVisible ? "fade-in" : ""}`}
    >
      {overlayPosition === "top" ? (
        <>
          {pill}
          {captionEl}
        </>
      ) : (
        <>
          {captionEl}
          {pill}
        </>
      )}
    </div>
  );
};

export default RecordingOverlay;
