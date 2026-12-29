/** A spreadsheet with its money cells marked, as the page and the contract share it. */
import { fromA1, type Pos } from "./cells.ts";

export interface Payout {
  cell: Pos;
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
