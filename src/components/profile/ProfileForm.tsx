import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Plus, Trash2, User } from "lucide-react";
import { commands, type Teammate } from "@/bindings";
import { Button } from "../ui/Button";
import { Input } from "../ui/Input";

// Shared form for the user's profile: name, company, and teammates (used so the
// AI can suggest assignees for action items). Reused by the first-run
// onboarding step and the Profile settings section.
export const ProfileForm: React.FC<{
  onSaved?: () => void;
  saveLabel?: string;
  // When true, save creates a NEW profile instead of updating the current one,
  // and the form starts blank.
  createMode?: boolean;
}> = ({ onSaved, saveLabel, createMode = false }) => {
  const { t } = useTranslation();
  const [name, setName] = useState("");
  const [company, setCompany] = useState("");
  const [teammates, setTeammates] = useState<Teammate[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (createMode) {
      setLoaded(true);
      return;
    }
    commands.getAppSettings().then((res) => {
      if (res.status === "ok") {
        setName(res.data.user_name ?? "");
        setCompany(res.data.company ?? "");
        setTeammates(res.data.teammates ?? []);
      }
      setLoaded(true);
    });
  }, [createMode]);

  const addTeammate = () =>
    setTeammates((ts) => [
      ...ts,
      { id: crypto.randomUUID(), name: "", role: null },
    ]);
  const patchTeammate = (id: string, patch: Partial<Teammate>) =>
    setTeammates((ts) =>
      ts.map((tm) => (tm.id === id ? { ...tm, ...patch } : tm)),
    );
  const removeTeammate = (id: string) =>
    setTeammates((ts) => ts.filter((tm) => tm.id !== id));

  const save = async () => {
    setSaving(true);
    const cleaned = teammates
      .filter((tm) => tm.name.trim().length > 0)
      .map((tm) => ({
        id: tm.id,
        name: tm.name.trim(),
        role: tm.role && tm.role.trim().length > 0 ? tm.role.trim() : null,
      }));
    if (createMode) {
      await commands.createProfile(name.trim(), company.trim(), cleaned);
    } else {
      await commands.updateUserProfile(name.trim(), company.trim(), cleaned);
    }
    setTeammates(cleaned);
    setSaving(false);
    onSaved?.();
  };

  if (!loaded) return null;

  return (
    <div className="space-y-5">
      <div className="space-y-1.5">
        <label className="text-sm font-medium">{t("profile.nameLabel")}</label>
        <Input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("profile.namePlaceholder")}
          className="w-full"
        />
      </div>

      <div className="space-y-1.5">
        <label className="text-sm font-medium">
          {t("profile.companyLabel")}
        </label>
        <Input
          value={company}
          onChange={(e) => setCompany(e.target.value)}
          placeholder={t("profile.companyPlaceholder")}
          className="w-full"
        />
      </div>

      <div className="space-y-2">
        <div>
          <label className="text-sm font-medium">
            {t("profile.teammatesLabel")}
          </label>
          <p className="text-xs text-mid-gray">{t("profile.teammatesHint")}</p>
        </div>

        <div className="space-y-2">
          {teammates.map((tm) => (
            <div key={tm.id} className="flex items-center gap-2">
              <User size={16} className="shrink-0 text-mid-gray" />
              <Input
                value={tm.name}
                onChange={(e) => patchTeammate(tm.id, { name: e.target.value })}
                placeholder={t("profile.teammateNamePlaceholder")}
                className="flex-1"
              />
              <Input
                value={tm.role ?? ""}
                onChange={(e) => patchTeammate(tm.id, { role: e.target.value })}
                placeholder={t("profile.teammateRolePlaceholder")}
                className="flex-1"
              />
              <button
                type="button"
                onClick={() => removeTeammate(tm.id)}
                className="rounded-lg p-1.5 text-mid-gray transition-colors hover:bg-mid-gray/10 hover:text-red-500"
                aria-label={t("profile.removeTeammate")}
              >
                <Trash2 size={16} />
              </button>
            </div>
          ))}
        </div>

        <Button
          variant="secondary"
          onClick={addTeammate}
          className="flex items-center gap-1.5"
        >
          <Plus size={14} />
          {t("profile.addTeammate")}
        </Button>
      </div>

      <Button onClick={save} disabled={saving}>
        {saveLabel ?? t("profile.save")}
      </Button>
    </div>
  );
};

export default ProfileForm;
