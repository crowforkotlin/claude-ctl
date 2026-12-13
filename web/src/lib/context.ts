import type { Json } from "./config";

// Match Magpie's context-window presets; K means 1,000 tokens, not 1,024.
export const contextWindows = [128_000, 200_000, 256_000, 400_000, 512_000, 1_000_000] as const;
export const minCompactTokens = 100_000;
export const initialCompactTokens = 272_000;

function scaledTokens(text: string, places: number, minimum: number): number | undefined {
  const match = /^(\d+)(?:\.(\d+))?$/.exec(text.trim());
  if (!match || (match[2]?.length ?? 0) > places) return undefined;
  // Build the integer as text first, rather than rounding a floating-point K value.
  const integer = match[1] + (match[2] ?? "").padEnd(places, "0");
  const tokens = Number(integer);
  return Number.isSafeInteger(tokens) && tokens >= minimum ? tokens : undefined;
}

export function tokensFromK(text: string, minimum = 1): number | undefined {
  return scaledTokens(text, 3, minimum);
}

export function tokensFromJson(value: Json | undefined, minimum = 1): number | undefined {
  if (typeof value === "number") return Number.isSafeInteger(value) && value >= minimum ? value : undefined;
  if (typeof value !== "string") return undefined;
  const match = /^(\d+(?:\.\d+)?)([kKmM]?)$/.exec(value.trim());
  if (!match) return undefined;
  return scaledTokens(match[1], match[2] ? (match[2].toLowerCase() === "k" ? 3 : 6) : 0, minimum);
}

export function formatK(tokens: number): string {
  const digits = String(tokens).padStart(4, "0");
  const fraction = digits.slice(-3).replace(/0+$/, "");
  return digits.slice(0, -3) + (fraction ? `.${fraction}` : "");
}

export function tokenSummary(tokens: number): string {
  return `${formatK(tokens)}K · ${tokens.toLocaleString("en-US")} tokens`;
}
