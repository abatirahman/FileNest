import type { ThemeMode } from "./types";

interface Rgb {
  r: number;
  g: number;
  b: number;
}

function parseHexColor(hex: string): Rgb {
  const clean = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return { r: 59, g: 130, b: 246 }; // Default clean blue (#3b82f6)
  }
  return {
    r: parseInt(clean.slice(0, 2), 16),
    g: parseInt(clean.slice(2, 4), 16),
    b: parseInt(clean.slice(4, 6), 16),
  };
}

function toHex({ r, g, b }: Rgb): string {
  const clamp = (n: number) => Math.max(0, Math.min(255, Math.round(n)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")
  );
}

function channelToLinear(c: number): number {
  const s = c / 255;
  return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

function relativeLuminance({ r, g, b }: Rgb): number {
  return (
    0.2126 * channelToLinear(r) +
    0.7152 * channelToLinear(g) +
    0.0722 * channelToLinear(b)
  );
}

function mixRgb(a: Rgb, b: Rgb, weightA: number): Rgb {
  const w = Math.max(0, Math.min(1, weightA));
  return {
    r: a.r * w + b.r * (1 - w),
    g: a.g * w + b.g * (1 - w),
    b: a.b * w + b.b * (1 - w),
  };
}

/**
 * Applies theme mode and custom accent color to the document root.
 * Uses crisp white ink (#ffffff) for primary blue (#3b82f6) and rich/medium accents,
 * automatically switching to dark ink (#0f172a) only for very bright custom accent colors.
 */
export function applyTheme(theme: ThemeMode, accentHex: string): void {
  const root = document.documentElement;
  root.setAttribute("data-theme", theme);

  const accent = parseHexColor(accentHex);
  const lumAccent = relativeLuminance(accent);

  // Perceptual UI threshold: primary blue (#3b82f6, lum ~0.235) and medium-saturated accents
  // read far more crisply with #ffffff, while bright yellows/ambers/pastels (lum > 0.40) use dark ink.
  const accentFg = lumAccent <= 0.4 ? "#ffffff" : "#0f172a";

  const hoverTarget: Rgb = { r: 0, g: 0, b: 0 };
  const accentHover = toHex(mixRgb(accent, hoverTarget, 0.85));

  const baseSurface: Rgb =
    theme === "dark" ? { r: 27, g: 32, b: 43 } : { r: 255, g: 255, b: 255 };
  const accentSoft = toHex(
    mixRgb(accent, baseSurface, theme === "dark" ? 0.22 : 0.14)
  );

  root.style.setProperty("--accent", toHex(accent));
  root.style.setProperty("--accent-hover", accentHover);
  root.style.setProperty("--accent-soft", accentSoft);
  root.style.setProperty("--accent-fg", accentFg);
}

export const ACCENT_PRESETS: ReadonlyArray<{ id: string; hex: string }> = [
  { id: "blue", hex: "#3b82f6" },
  { id: "emerald", hex: "#10b981" },
  { id: "amber", hex: "#f59e0b" },
  { id: "rose", hex: "#e11d48" },
  { id: "violet", hex: "#7c3aed" },
  { id: "slate", hex: "#475569" },
];
