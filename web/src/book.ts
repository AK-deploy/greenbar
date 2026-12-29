/** A spreadsheet with its money cells marked. */
import { fromA1, pos, split, type Pos } from "./cells.ts";

export interface Payout {
  cell: Pos;
  /** A person's name on the page; a Stellar address on the network. */
  to: string;
}

export interface Book {
  cells: Map<Pos, string>;
  tabs: string[];
  moneyIn: Pos;
  payouts: Payout[];
  /** Cells someone may retype after publishing, and who. */
  editors: Map<Pos, string>;
}

/** Reads the `A1<tab>text` lines that sample sheets are kept in. */
export function readTsv(tsv: string): Map<Pos, string> {
  const cells = new Map<Pos, string>();
  for (const line of tsv.split("\n")) {
    const cut = line.indexOf("\t");
    if (cut > 0) cells.set(fromA1(line.slice(0, cut)), line.slice(cut + 1));
  }
  return cells;
}

export function isFormula(text: string | undefined): boolean {
  return text !== undefined && text.startsWith("=");
}

/** Whether a cell's text is a plain number, date or percentage. */
export function isNumber(text: string | undefined): boolean {
  return text !== undefined && /^-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?%?$|^\d{4}-\d\d-\d\d$/i.test(text.trim());
}

/** The nearest words to the left of a cell, which is how sheets name a row. */
export function labelOf(cells: Map<Pos, string>, at: Pos): string | null {
  const { tab, row, col } = split(at);
  for (let c = col - 1; c >= 0; c--) {
    const text = cells.get(pos(tab, row, c));
    if (text && !isFormula(text) && !isNumber(text)) return text.replace(/^'/, "").trim() || null;
  }
  return null;
}

/** The names people are paid under, each once, in the order the sheet pays them. */
export function peopleOf(book: Book): string[] {
  return [...new Set(book.payouts.map((p) => p.to))];
}
