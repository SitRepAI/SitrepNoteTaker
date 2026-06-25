import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands } from "@/bindings";
import { ProfileForm } from "../../profile/ProfileForm";
import { Button } from "../../ui/Button";

// Editable Profile settings: edit the current profile, plus add / switch
// profiles (switching reloads into the startup picker).
export const ProfileSettings: React.FC = () => {
  const { t } = useTranslation();
  const [adding, setAdding] = useState(false);

  return (
    <div className="mx-auto w-full max-w-2xl space-y-6">
      <div>
        <h1 className="text-xl font-semibold">{t("profile.title")}</h1>
        <p className="text-sm text-mid-gray">{t("profile.subtitle")}</p>
      </div>

      <ProfileForm onSaved={() => toast.success(t("profile.saved"))} />

      <div className="space-y-3 border-t border-mid-gray/15 pt-5">
        <h2 className="text-sm font-semibold">{t("profile.manage")}</h2>
        {adding ? (
          <ProfileForm
            createMode
            saveLabel={t("profilePicker.create")}
            onSaved={() => window.location.reload()}
          />
        ) : (
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" onClick={() => setAdding(true)}>
              {t("profile.addProfile")}
            </Button>
            <Button
              variant="secondary"
              onClick={() => window.location.reload()}
            >
              {t("profile.switchProfile")}
            </Button>
            <Button
              variant="danger-ghost"
              onClick={async () => {
                await commands.logoutProfile();
                window.location.reload();
              }}
            >
              {t("profile.logout")}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
};

export default ProfileSettings;
