import React, { useEffect, useState } from "react";
import { commands, type Profile } from "@/bindings";
import { ProfileOnboarding } from "../onboarding/ProfileOnboarding";
import { ProfilePicker } from "./ProfilePicker";

// Decides the startup profile experience:
//  - no profiles yet  -> first-run onboarding (create one)
//  - already logged in -> straight to the app (home)
//  - logged out with profiles -> the macOS-style picker
export const ProfileGate: React.FC<{ onComplete: () => void }> = ({
  onComplete,
}) => {
  const [profiles, setProfiles] = useState<Profile[] | null>(null);

  useEffect(() => {
    Promise.all([commands.listProfiles(), commands.getAppSettings()]).then(
      ([pRes, sRes]) => {
        const list = pRes.status === "ok" ? pRes.data : [];
        const current =
          sRes.status === "ok" ? sRes.data.current_profile_id : null;
        // Already logged in (active profile still exists) → go straight to home.
        if (current && list.some((p) => p.id === current)) {
          onComplete();
          return;
        }
        setProfiles(list);
      },
    );
  }, [onComplete]);

  if (profiles === null) return null;
  if (profiles.length === 0) {
    return <ProfileOnboarding onComplete={onComplete} />;
  }
  return <ProfilePicker onSelected={onComplete} />;
};

export default ProfileGate;
