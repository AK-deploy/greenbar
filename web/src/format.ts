import type { Value } from "./engine.ts";
import { toDollars } from "./deal.ts";

const whole = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });
const cents = new Intl.NumberFormat("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const loose = new Intl.NumberFormat("en-US", { maximumFractionDigits: 4 });

/** `$1,250` or `$1,250.50`. */
export function money(n: number): string {
  const rounded = Math.round(n * 100) / 100;
  const text = (Number.isInteger(rounded) ? whole : cents).format(Math.abs(rounded));
  return `${rounded < 0 ? "−" : ""}$${text}`;
}

/** `$1.2M`, for tight places. */
export function shortMoney(n: number): string {
  for (const [size, mark] of [[1e9, "B"], [1e6, "M"], [1e3, "K"]] as const) {
    if (n >= size) return `$${Number((n / size).toFixed(n < size * 10 ? 2 : 1))}${mark}`;
  }
  return `$${whole.format(n)}`;
}

/** How a cell shows on the sheet. `text` is what was typed there. */
export function show(value: Value | undefined, text: string, isMoney = false): string {
  if (!value) return "";
  switch (value.kind) {
    case "number": {
      // Typed percentages and dates show as typed.
      if (/^[^=].*%$|^\d{4}-\d\d-\d\d$/.test(text)) return text;
      const n = toDollars(value.n);
      if (isMoney || Math.abs(n) >= 1000) return (Number.isInteger(Math.round(n * 100) / 100) ? whole : cents).format(n);
      return loose.format(n).replace(/^-/, "−");
    }
    case "logical":
      return value.b ? "TRUE" : "FALSE";
    case "text":
      return value.t;
    case "fault":
      return value.label;
    case "empty":
      return "";
  }
}

/** `GABC…WXYZ`. */
export function shortAddress(address: string): string {
  return `${address.slice(0, 4)}…${address.slice(-4)}`;
}

export const EXPLORER = "https://stellar.expert/explorer/testnet";
