import React, { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { SettingContainer } from "../ui/SettingContainer";
import { Input } from "../ui/Input";
import { useSettings } from "../../hooks/useSettings";

interface WakeWordProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const WakeWord: React.FC<WakeWordProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("wake_word_enabled") ?? false;
    const savedPhrase = getSetting("wake_word_phrase") ?? "hey sitrep";

    // Local state so typing feels responsive; persist on blur / debounce.
    const [phrase, setPhrase] = useState(savedPhrase);
    const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
      setPhrase(savedPhrase);
    }, [savedPhrase]);

    const persistPhrase = (value: string) => {
      const trimmed = value.trim();
      if (trimmed.length === 0 || trimmed === savedPhrase) return;
      updateSetting("wake_word_phrase", trimmed);
    };

    const handleChange = (value: string) => {
      setPhrase(value);
      if (debounceRef.current) clearTimeout(debounceRef.current);
      debounceRef.current = setTimeout(() => persistPhrase(value), 600);
    };

    return (
      <>
        <ToggleSwitch
          checked={enabled}
          onChange={(value) => updateSetting("wake_word_enabled", value)}
          isUpdating={isUpdating("wake_word_enabled")}
          label={t("settings.advanced.wakeWord.label")}
          description={t("settings.advanced.wakeWord.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
          tooltipPosition="bottom"
        />
        {enabled && (
          <SettingContainer
            title={t("settings.advanced.wakeWord.phraseLabel")}
            description={t("settings.advanced.wakeWord.phraseHelp")}
            descriptionMode={descriptionMode}
            grouped={grouped}
          >
            <Input
              variant="compact"
              value={phrase}
              spellCheck={false}
              autoCapitalize="none"
              placeholder={t("settings.advanced.wakeWord.phrasePlaceholder")}
              onChange={(e) => handleChange(e.target.value)}
              onBlur={() => {
                if (debounceRef.current) clearTimeout(debounceRef.current);
                persistPhrase(phrase);
              }}
            />
          </SettingContainer>
        )}
      </>
    );
  },
);
