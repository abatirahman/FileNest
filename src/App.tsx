import { useCallback, useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { OrganizeView } from "./components/OrganizeView";
import { RenameView } from "./components/RenameView";
import { VaultsView } from "./components/VaultsView";
import { SettingsView } from "./components/SettingsView";
import {
  getAppState,
  getUndoAvailability,
  updatePreferences,
} from "./lib/api";
import { applyTheme } from "./lib/theme";
import { translations } from "./i18n/translations";
import type {
  AppStateConfig,
  NavSection,
  PreferencesUpdate,
  UndoAvailability,
} from "./lib/types";

export function App() {
  const [config, setConfig] = useState<AppStateConfig>({
    language: "en",
    theme: "dark",
    accentColor: "#3b82f6",
    autoLockMinutes: 5,
    knownVaults: [],
  });
  const [undoState, setUndoState] = useState<UndoAvailability>({
    lastOrganize: null,
    lastRename: null,
  });
  const [activeSection, setActiveSection] = useState<NavSection>("organize");
  const [ready, setReady] = useState(false);

  const refreshUndo = useCallback(async () => {
    try {
      const avail = await getUndoAvailability();
      setUndoState(avail);
    } catch {
      // Ignore outside Tauri runtime
    }
  }, []);

  useEffect(() => {
    Promise.all([getAppState(), getUndoAvailability()])
      .then(([loaded, avail]) => {
        setConfig(loaded);
        setUndoState(avail);
        applyTheme(loaded.theme, loaded.accentColor);
        document.documentElement.lang = loaded.language;
      })
      .finally(() => setReady(true));
  }, []);

  useEffect(() => {
    applyTheme(config.theme, config.accentColor);
    document.documentElement.lang = config.language;
  }, [config.theme, config.accentColor, config.language]);

  const handleUpdatePreferences = useCallback(
    async (patch: PreferencesUpdate) => {
      const updated = await updatePreferences(patch);
      setConfig(updated);
    },
    []
  );

  const t = translations[config.language];

  if (!ready) {
    return (
      <div
        className="h-full w-full flex items-center justify-center"
        style={{ backgroundColor: "var(--bg-app)" }}
      />
    );
  }

  return (
    <div
      className="h-full w-full flex overflow-hidden"
      style={{
        backgroundColor: "var(--bg-app)",
        color: "var(--text-primary)",
      }}
    >
      <Sidebar
        active={activeSection}
        onSelect={setActiveSection}
        t={t}
      />

      <main className="flex-1 h-full overflow-y-auto">
        {activeSection === "organize" && (
          <OrganizeView
            t={t}
            lastUndo={undoState.lastOrganize}
            onRefreshUndo={refreshUndo}
          />
        )}

        {activeSection === "rename" && (
          <RenameView
            t={t}
            lastUndo={undoState.lastRename}
            onRefreshUndo={refreshUndo}
          />
        )}

        {activeSection === "vaults" && <VaultsView t={t} />}

        {activeSection === "settings" && (
          <SettingsView
            config={config}
            onUpdate={handleUpdatePreferences}
            t={t}
          />
        )}
      </main>
    </div>
  );
}
export default App;
