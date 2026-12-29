import { readFileSync } from "node:fs";
import type { Book } from "../src/book.ts";
import { fromA1 } from "../src/cells.ts";
import { Trial, type Deal } from "../src/deal.ts";
import { Engine } from "../src/engine.ts";

export const engine = await Engine.load(readFileSync(new URL("../public/engine.wasm", import.meta.url)));

/** A one-tab sheet from `{ A1: "text" }`, with money in at B1. */
export function sheet(cells: Record<string, string>, pays: Record<string, string>, moneyIn = "B1"): Book {
  return {
    cells: new Map(Object.entries(cells).map(([at, text]) => [fromA1(at), text])),
    tabs: ["Sheet1"],
    moneyIn: fromA1(moneyIn),
    payouts: Object.entries(pays).map(([at, to]) => ({ cell: fromA1(at), to })),
    editors: new Map(),
  };
}

export function program(cells: Book["cells"], tabs = ["Sheet1"]): Uint8Array {
  const built = engine.build(cells, tabs);
  if (!built.ok) throw new Error(built.why);
  return built.program;
}

export function tryOut(book: Book): Deal & { reach: number } {
  const trial = new Trial(engine, program(book.cells, book.tabs), book, new Map(), 1_798_000_000);
  const reach = trial.reach();
  return { ...trial.run(reach), reach };
}
