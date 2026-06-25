import React from "react";
import { useTranslation } from "react-i18next";
import { ProfileForm } from "../profile/ProfileForm";

// First-run step: capture the user's name, company, and teammates.
export const ProfileOnboarding: React.FC<{ onComplete: () => void }> = ({
  onComplete,
}) => {
  const { t } = useTranslation();
  return (
    <div className="flex min-h-screen items-center justify-center p-6">
      <div className="w-full max-w-lg space-y-6">
        <div className="space-y-1 text-center">
          <h1 className="text-2xl font-semibold">
            {t("onboarding.profile.title")}
          </h1>
          <p className="text-sm text-mid-gray">
            {t("onboarding.profile.subtitle")}
          </p>
        </div>
        <ProfileForm
          onSaved={onComplete}
          saveLabel={t("onboarding.profile.continue")}
          createMode
        />
      </div>
    </div>
  );
};

export default ProfileOnboarding;
