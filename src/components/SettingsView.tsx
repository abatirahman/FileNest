import { Check } from "lucide-react";
import { ACCENT_PRESETS } from "../lib/theme";
import type {
  AppStateConfig,
  Language,
  PreferencesUpdate,
  ThemeMode,
} from "../lib/types";
import type { TranslationSchema } from "../i18n/translations";

interface SettingsViewProps {
  config: AppStateConfig;
  onUpdate: (patch: PreferencesUpdate) => Promise<void>;
  t: TranslationSchema;
}

const AUTO_LOCK_CHOICES = [1, 5, 15, 30, 60];

export function SettingsView({ config, onUpdate, t }: SettingsViewProps) {
  const normalizedAccent = config.accentColor.toLowerCase();

  return (
    <div className="fn-view-enter max-w-2xl mx-auto py-6 px-6 flex flex-col gap-6">
      <header>
        <h2
          className="text-xl font-semibold m-0"
          style={{ color: "var(--text-primary)" }}
        >
          {t.settings.title}
        </h2>
        <p
          className="mt-1 mb-0 text-[14.5px]"
          style={{ color: "var(--text-muted)" }}
        >
          {t.settings.subtitle}
        </p>
      </header>

      {/* Language Section */}
      <section
        className="p-5 rounded-xl border"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-color)",
        }}
      >
        <h3
          className="text-[15px] font-semibold m-0"
          style={{ color: "var(--text-primary)" }}
        >
          {t.settings.languageSection}
        </h3>
        <p
          className="mt-1 mb-4 text-[14px]"
          style={{ color: "var(--text-muted)" }}
        >
          {t.settings.languageDesc}
        </p>
        <div className="grid grid-cols-2 gap-3">
          {(
            [
              { id: "en", label: t.settings.langEnglish },
              { id: "id", label: t.settings.langIndonesian },
            ] as Array<{ id: Language; label: string }>
          ).map((item) => {
            const selected = config.language === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onUpdate({ language: item.id })}
                aria-pressed={selected}
                className="fn-btn justify-between px-4"
                style={{
                  backgroundColor: selected
                    ? "var(--accent)"
                    : "var(--bg-elevated)",
                  color: selected ? "var(--accent-fg)" : "var(--text-primary)",
                  border: selected
                    ? "1px solid transparent"
                    : "1px solid var(--border-color)",
                }}
              >
                <span>{item.label}</span>
                {selected && <Check className="w-4 h-4 shrink-0" />}
              </button>
            );
          })}
        </div>
      </section>

      {/* Appearance & Accent Section (Zero WCAG badges, zero raw #hex badges) */}
      <section
        className="p-5 rounded-xl border"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-color)",
        }}
      >
        <h3
          className="text-[15px] font-semibold m-0"
          style={{ color: "var(--text-primary)" }}
        >
          {t.settings.appearanceSection}
        </h3>
        <p
          className="mt-1 mb-4 text-[14px]"
          style={{ color: "var(--text-muted)" }}
        >
          {t.settings.appearanceDesc}
        </p>

        <div className="grid grid-cols-2 gap-3 mb-5">
          {(
            [
              { id: "dark", label: t.settings.themeDark },
              { id: "light", label: t.settings.themeLight },
            ] as Array<{ id: ThemeMode; label: string }>
          ).map((mode) => {
            const selected = config.theme === mode.id;
            return (
              <button
                key={mode.id}
                type="button"
                onClick={() => onUpdate({ theme: mode.id })}
                aria-pressed={selected}
                className="fn-btn justify-between px-4"
                style={{
                  backgroundColor: selected
                    ? "var(--accent)"
                    : "var(--bg-elevated)",
                  color: selected ? "var(--accent-fg)" : "var(--text-primary)",
                  border: selected
                    ? "1px solid transparent"
                    : "1px solid var(--border-color)",
                }}
              >
                <span>{mode.label}</span>
                {selected && <Check className="w-4 h-4 shrink-0" />}
              </button>
            );
          })}
        </div>

        <div>
          <div
            className="text-[14px] font-medium mb-2.5"
            style={{ color: "var(--text-secondary)" }}
          >
            {t.settings.accentLabel}
          </div>
          <div className="flex flex-wrap items-center gap-2.5">
            {ACCENT_PRESETS.map((preset) => {
              const isSelected = normalizedAccent === preset.hex;
              const name =
                t.settings.accentNames[preset.id] ?? preset.id;
              return (
                <button
                  key={preset.id}
                  type="button"
                  onClick={() => onUpdate({ accentColor: preset.hex })}
                  aria-pressed={isSelected}
                  className="fn-btn px-3.5"
                  style={{
                    backgroundColor: isSelected
                      ? "var(--accent)"
                      : "var(--bg-elevated)",
                    color: isSelected
                      ? "var(--accent-fg)"
                      : "var(--text-primary)",
                    border: isSelected
                      ? "1px solid transparent"
                      : "1px solid var(--border-color)",
                  }}
                >
                  <span
                    aria-hidden="true"
                    className="w-3.5 h-3.5 rounded-full shrink-0"
                    style={{
                      backgroundColor: preset.hex,
                      boxShadow: isSelected
                        ? "0 0 0 2px var(--accent-fg)"
                        : "none",
                    }}
                  />
                  <span>{name}</span>
                </button>
              );
            })}

            <label
              className="fn-btn fn-btn-secondary px-3.5 cursor-pointer"
              htmlFor="custom-accent-picker"
            >
              <input
                id="custom-accent-picker"
                type="color"
                value={normalizedAccent}
                onChange={(e) => onUpdate({ accentColor: e.target.value })}
                aria-label={t.settings.customColor}
                className="w-5 h-5 rounded border-0 p-0 bg-transparent cursor-pointer"
              />
              <span>{t.settings.customColor}</span>
            </label>
          </div>
        </div>
      </section>

      {/* Auto-lock Section */}
      <section
        className="p-5 rounded-xl border"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-color)",
        }}
      >
        <h3
          className="text-[15px] font-semibold m-0"
          style={{ color: "var(--text-primary)" }}
        >
          {t.settings.securitySection}
        </h3>
        <div className="mt-3 flex flex-row items-center justify-between gap-5">
          <div style={{ flex: "1 1 auto", minWidth: 0 }}>
            <label
              htmlFor="auto-lock-select"
              className="block text-[14.5px] font-medium"
              style={{ color: "var(--text-secondary)" }}
            >
              {t.settings.autoLockLabel}
            </label>
            <p
              className="mt-0.5 mb-0 text-[13.5px]"
              style={{ color: "var(--text-muted)" }}
            >
              {t.settings.autoLockDesc}
            </p>
          </div>
          <select
            id="auto-lock-select"
            className="fn-select shrink-0"
            style={{ width: "160px", flexShrink: 0 }}
            value={config.autoLockMinutes}
            onChange={(e) =>
              onUpdate({ autoLockMinutes: Number(e.target.value) })
            }
          >
            {AUTO_LOCK_CHOICES.map((mins) => (
              <option key={mins} value={mins}>
                {t.settings.minutesOption(mins)}
              </option>
            ))}
          </select>
        </div>
      </section>

      {/* Local Operation Guarantee */}
      <section
        className="p-5 rounded-xl border"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-color)",
        }}
      >
        <h3
          className="text-[15px] font-semibold m-0"
          style={{ color: "var(--text-primary)" }}
        >
          {t.settings.privacySection}
        </h3>
        <p
          className="mt-1.5 mb-0 text-[14px]"
          style={{ color: "var(--text-muted)" }}
        >
          {t.settings.privacyBody}
        </p>
      </section>
    </div>
  );
}
