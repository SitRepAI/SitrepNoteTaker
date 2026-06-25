import React from "react";
import { useTranslation } from "react-i18next";
import {
  CheckSquare,
  Cog,
  FileText,
  FlaskConical,
  History,
  Home,
  Info,
  Radio,
  Sparkles,
  Cpu,
  Mic,
  ListTodo,
  UserCog,
  UserCircle2,
  LogOut,
} from "lucide-react";
import SitRepTextLogo from "./icons/SitRepTextLogo";
import { commands } from "@/bindings";
import { useSettings } from "../hooks/useSettings";
import { HomeDashboard } from "./home/HomeDashboard";
import { NotesPage } from "./notes/NotesPage";
import { TasksPage } from "./tasks/TasksPage";
import { MeetingView } from "./meeting/MeetingView";
import {
  GeneralSettings,
  AdvancedSettings,
  HistorySettings,
  DebugSettings,
  AboutSettings,
  PostProcessingSettings,
  ModelsSettings,
  TasksSettings,
  ProfileSettings,
} from "./settings";

export type SidebarSection = keyof typeof SECTIONS_CONFIG;

interface IconProps {
  width?: number | string;
  height?: number | string;
  size?: number | string;
  className?: string;
  [key: string]: any;
}

/// Props passed to every top-level section component so they can navigate to
/// another section (e.g. the dashboard "Start meeting" button → meeting view).
/// `section` is a `string` (not `SidebarSection`) to avoid a circular type
/// reference with `SECTIONS_CONFIG`; callers pass valid section ids.
export interface SectionProps {
  onNavigate?: (section: string) => void;
}

interface SectionConfig {
  labelKey: string;
  icon: React.ComponentType<IconProps>;
  component: React.ComponentType<SectionProps>;
  enabled: (settings: any) => boolean;
}

export const SECTIONS_CONFIG = {
  home: {
    labelKey: "sidebar.home",
    icon: Home,
    component: HomeDashboard,
    enabled: () => true,
  },
  meeting: {
    labelKey: "sidebar.meeting",
    icon: Radio,
    component: MeetingView,
    enabled: () => true,
  },
  notes: {
    labelKey: "sidebar.notes",
    icon: FileText,
    component: NotesPage,
    enabled: () => true,
  },
  actionItems: {
    labelKey: "sidebar.actionItems",
    icon: CheckSquare,
    component: TasksPage,
    enabled: () => true,
  },
  general: {
    labelKey: "sidebar.general",
    icon: Mic,
    component: GeneralSettings,
    enabled: () => true,
  },
  profile: {
    labelKey: "sidebar.profile",
    icon: UserCog,
    component: ProfileSettings,
    enabled: () => true,
  },
  models: {
    labelKey: "sidebar.models",
    icon: Cpu,
    component: ModelsSettings,
    enabled: () => true,
  },
  advanced: {
    labelKey: "sidebar.advanced",
    icon: Cog,
    component: AdvancedSettings,
    enabled: () => true,
  },
  history: {
    labelKey: "sidebar.history",
    icon: History,
    component: HistorySettings,
    enabled: () => true,
  },
  postprocessing: {
    labelKey: "sidebar.postProcessing",
    icon: Sparkles,
    component: PostProcessingSettings,
    enabled: (settings) => settings?.post_process_enabled ?? false,
  },
  tasks: {
    labelKey: "sidebar.tasks",
    icon: ListTodo,
    // Always visible: notes/meetings need this local model to produce
    // summaries + action items, so the selector must be reachable.
    enabled: () => true,
    component: TasksSettings,
  },
  debug: {
    labelKey: "sidebar.debug",
    icon: FlaskConical,
    component: DebugSettings,
    enabled: (settings) => settings?.debug_mode ?? false,
  },
  about: {
    labelKey: "sidebar.about",
    icon: Info,
    component: AboutSettings,
    enabled: () => true,
  },
} as const satisfies Record<string, SectionConfig>;

interface SidebarProps {
  activeSection: SidebarSection;
  onSectionChange: (section: SidebarSection) => void;
}

const NavItem: React.FC<{
  section: {
    id: SidebarSection;
    labelKey: string;
    icon: SectionConfig["icon"];
  };
  isActive: boolean;
  onSelect: (section: SidebarSection) => void;
}> = ({ section, isActive, onSelect }) => {
  const { t } = useTranslation();
  const Icon = section.icon;
  const label = t(section.labelKey);

  return (
    <button
      type="button"
      onClick={() => onSelect(section.id)}
      title={label}
      className={`group flex w-full items-center gap-3 rounded-lg px-3 py-2 text-start transition-colors ${
        isActive
          ? "bg-logo-primary text-logo-stroke font-semibold shadow-sm"
          : "text-mid-gray hover:bg-mid-gray/10 hover:text-text"
      }`}
    >
      <Icon
        width={18}
        height={18}
        className={`shrink-0 transition-colors ${
          isActive ? "" : "text-mid-gray group-hover:text-text"
        }`}
      />
      <span className="text-sm truncate">{label}</span>
    </button>
  );
};

export const Sidebar: React.FC<SidebarProps> = ({
  activeSection,
  onSectionChange,
}) => {
  const { t } = useTranslation();
  const { settings } = useSettings();

  const availableSections = Object.entries(SECTIONS_CONFIG)
    .filter(([_, config]) => config.enabled(settings))
    .map(([id, config]) => ({ id: id as SidebarSection, ...config }));

  const PRIMARY: SidebarSection[] = ["home", "meeting", "notes", "actionItems"];
  const primarySections = availableSections.filter((s) =>
    PRIMARY.includes(s.id),
  );
  const settingsSections = availableSections.filter(
    (s) => !PRIMARY.includes(s.id),
  );

  return (
    <nav className="flex flex-col w-52 h-full shrink-0 border-e border-mid-gray/20 bg-mid-gray/5">
      <div className="flex items-center px-4 py-5">
        <SitRepTextLogo width={116} />
      </div>

      <div className="flex flex-1 flex-col gap-1 overflow-y-auto px-3 pb-4">
        {primarySections.map((section) => (
          <NavItem
            key={section.id}
            section={section}
            isActive={activeSection === section.id}
            onSelect={onSectionChange}
          />
        ))}

        {settingsSections.length > 0 && (
          <p className="px-3 pt-5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-mid-gray/70">
            {t("sidebar.groupSettings")}
          </p>
        )}

        {settingsSections.map((section) => (
          <NavItem
            key={section.id}
            section={section}
            isActive={activeSection === section.id}
            onSelect={onSectionChange}
          />
        ))}
      </div>

      {/* Current profile + log out */}
      <div className="border-t border-mid-gray/15 p-3">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => onSectionChange("profile" as SidebarSection)}
            title={t("sidebar.profile")}
            className="flex min-w-0 flex-1 items-center gap-2 rounded-lg p-1 text-start transition-colors hover:bg-mid-gray/10"
          >
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-logo-primary/15 text-logo-primary">
              <UserCircle2 size={18} />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-medium">
                {settings?.user_name || t("sidebar.profile")}
              </span>
              {settings?.company && (
                <span className="block truncate text-xs text-mid-gray">
                  {settings.company}
                </span>
              )}
            </span>
          </button>
          <button
            type="button"
            onClick={async () => {
              await commands.logoutProfile();
              window.location.reload();
            }}
            title={t("profile.logout")}
            aria-label={t("profile.logout")}
            className="shrink-0 rounded-lg p-2 text-mid-gray transition-colors hover:bg-mid-gray/10 hover:text-text"
          >
            <LogOut size={16} />
          </button>
        </div>
      </div>
    </nav>
  );
};
