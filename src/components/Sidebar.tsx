import { FolderKanban, FilePenLine, Lock, Settings } from "lucide-react";
import type { NavSection } from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface SidebarProps {
  active: NavSection;
  onSelect: (section: NavSection) => void;
  t: TranslationSchema;
}

export function Sidebar({ active, onSelect, t }: SidebarProps) {
  const primaryItems: Array<{
    id: NavSection;
    label: string;
    Icon: typeof FolderKanban;
  }> = [
    { id: "organize", label: t.nav.organize, Icon: FolderKanban },
    { id: "rename", label: t.nav.rename, Icon: FilePenLine },
    { id: "vaults", label: t.nav.vaults, Icon: Lock },
  ];

  return (
    <aside
      aria-label="Primary navigation"
      className="w-52 shrink-0 flex flex-col justify-between border-r"
      style={{
        backgroundColor: "var(--bg-sidebar)",
        borderColor: "var(--border-color)",
      }}
    >
      <div className="p-3">
        {/* Plain crisp FileNest title — zero status dots, zero gradients, zero badges */}
        <div className="px-3 pt-2 pb-4">
          <h1
            className="text-[17px] font-semibold tracking-tight m-0"
            style={{ color: "var(--text-primary)" }}
          >
            FileNest
          </h1>
        </div>

        <nav className="flex flex-col gap-1">
          {primaryItems.map(({ id, label, Icon }) => {
            const isActive = active === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => onSelect(id)}
                aria-current={isActive ? "page" : undefined}
                className={`w-full min-h-[40px] px-3 rounded-lg flex items-center gap-2.5 text-left text-[14.5px] cursor-pointer transition-opacity ${
                  isActive ? "font-semibold" : "font-medium"
                }`}
                style={{
                  backgroundColor: isActive ? "var(--accent)" : "transparent",
                  color: isActive ? "var(--accent-fg)" : "var(--text-secondary)",
                }}
              >
                <Icon className="w-[18px] h-[18px] shrink-0" strokeWidth={2} />
                <span className="truncate">{label}</span>
              </button>
            );
          })}
        </nav>
      </div>

      <div
        className="p-3 border-t"
        style={{ borderColor: "var(--border-color)" }}
      >
        <button
          type="button"
          onClick={() => onSelect("settings")}
          aria-current={active === "settings" ? "page" : undefined}
          className={`w-full min-h-[40px] px-3 rounded-lg flex items-center gap-2.5 text-left text-[14.5px] cursor-pointer transition-opacity ${
            active === "settings" ? "font-semibold" : "font-medium"
          }`}
          style={{
            backgroundColor:
              active === "settings" ? "var(--accent)" : "transparent",
            color:
              active === "settings"
                ? "var(--accent-fg)"
                : "var(--text-secondary)",
          }}
        >
          <Settings className="w-[18px] h-[18px] shrink-0" strokeWidth={2} />
          <span className="truncate">{t.nav.settings}</span>
        </button>
      </div>
    </aside>
  );
}
