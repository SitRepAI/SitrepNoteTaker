import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowLeft, Check, Plus, Trash2, UserCircle2, X } from "lucide-react";
import { commands, type Profile } from "@/bindings";
import { ProfileForm } from "./ProfileForm";

// macOS-style startup picker: choose which local profile to use (no password).
// Also supports creating and deleting profiles.
export const ProfilePicker: React.FC<{ onSelected: () => void }> = ({
  onSelected,
}) => {
  const { t } = useTranslation();
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [creating, setCreating] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  const reload = useCallback(async () => {
    const res = await commands.listProfiles();
    setProfiles(res.status === "ok" ? res.data : []);
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  const pick = async (id: string) => {
    await commands.switchProfile(id);
    onSelected();
  };

  const remove = async (id: string) => {
    await commands.deleteProfile(id);
    setConfirmDelete(null);
    await reload();
  };

  if (profiles === null) return null;

  if (creating) {
    return (
      <div className="flex min-h-screen items-center justify-center p-6">
        <div className="w-full max-w-lg space-y-6">
          <button
            type="button"
            onClick={() => setCreating(false)}
            className="flex items-center gap-1.5 text-sm text-mid-gray transition-colors hover:text-text"
          >
            <ArrowLeft size={16} />
            {t("profilePicker.back")}
          </button>
          <h1 className="text-center text-2xl font-semibold">
            {t("profilePicker.newTitle")}
          </h1>
          <ProfileForm
            createMode
            onSaved={onSelected}
            saveLabel={t("profilePicker.create")}
          />
        </div>
      </div>
    );
  }

  return (
    <div className="flex min-h-screen flex-col items-center justify-center gap-10 p-6">
      <h1 className="text-2xl font-semibold">{t("profilePicker.title")}</h1>
      <div className="flex flex-wrap items-start justify-center gap-6">
        {profiles.map((p) => (
          <div key={p.id} className="group relative w-32">
            <button
              type="button"
              onClick={() => pick(p.id)}
              className="flex w-full flex-col items-center gap-3"
            >
              <span className="flex h-20 w-20 items-center justify-center rounded-full bg-logo-primary/15 text-logo-primary transition-transform group-hover:scale-105">
                <UserCircle2 size={48} />
              </span>
              <span className="w-full text-center">
                <span className="block truncate text-sm font-medium">
                  {p.name || t("profilePicker.unnamed")}
                </span>
                {p.company && (
                  <span className="block truncate text-xs text-mid-gray">
                    {p.company}
                  </span>
                )}
              </span>
            </button>

            {confirmDelete === p.id ? (
              <div className="absolute -top-1 end-0 flex items-center gap-1 rounded-full bg-background p-1 shadow">
                <button
                  type="button"
                  onClick={() => remove(p.id)}
                  className="rounded-full p-1 text-red-500 hover:bg-red-500/10"
                  aria-label={t("profilePicker.confirmDelete")}
                >
                  <Check size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmDelete(null)}
                  className="rounded-full p-1 text-mid-gray hover:bg-mid-gray/10"
                  aria-label={t("profilePicker.cancelDelete")}
                >
                  <X size={14} />
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmDelete(p.id)}
                className="absolute -top-1 end-0 rounded-full bg-background p-1 text-mid-gray opacity-0 shadow transition-opacity hover:text-red-500 focus:opacity-100 group-hover:opacity-100"
                aria-label={t("profilePicker.delete")}
              >
                <Trash2 size={14} />
              </button>
            )}
          </div>
        ))}

        <button
          type="button"
          onClick={() => setCreating(true)}
          className="group flex w-32 flex-col items-center gap-3"
        >
          <span className="flex h-20 w-20 items-center justify-center rounded-full border-2 border-dashed border-mid-gray/40 text-mid-gray transition-colors group-hover:border-logo-primary group-hover:text-logo-primary">
            <Plus size={36} />
          </span>
          <span className="text-sm font-medium text-mid-gray">
            {t("profilePicker.add")}
          </span>
        </button>
      </div>
    </div>
  );
};

export default ProfilePicker;
