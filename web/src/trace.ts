/** Shows where a number came from. */
import type { Book } from "./book.ts";
import { isFormula } from "./book.ts";
import { fromA1, split, type Pos } from "./cells.ts";
import type { Engine, Value } from "./engine.ts";
import { show } from "./format.ts";

/** Every cell a formula rests on, with how many steps away it is. */
export function trail(engine: Engine, program: Uint8Array, book: Book, from: Pos): Map<Pos, number> {
  const steps = new Map([[from, 0]]);
  const queue = [from];
  for (let at = queue.shift(); at !== undefined; at = queue.shift()) {
    if (!isFormula(book.cells.get(at))) continue;
    for (const next of engine.reads(program, at)) {
      if (!steps.has(next)) steps.set(next, steps.get(at)! + 1), queue.push(next);
    }
  }
  return steps;
}

/** The formula with the numbers in place of the cell names. */
export function filledIn(formula: string, at: Pos, book: Book, values: Map<Pos, Value>): string {
  const { tab } = split(at);
  return formula
    .slice(1)
    .split(/("(?:[^"]|"")*")/)
    .map((part, i) =>
      i % 2
        ? part
        : part.replace(/,/g, " , ").replace(/(?<![\w!$'.:])\$?([A-Z]{1,2})\$?([1-9]\d*)(?![\w(:!])/g, (_, col, row) => {
            const cell = fromA1(col + row, tab);
            return show(values.get(cell), book.cells.get(cell) ?? "") || "0";
          }),
    )
    .join("");
}
