/** Finds the money cell and the people in a sheet nobody has marked yet. */
import type { Book } from "./book.ts";
import { isFormula, isNumber, labelOf, namesOf } from "./book.ts";
import { split, type Pos } from "./cells.ts";
import type { Engine } from "./engine.ts";

const MONEY_WORDS = /\b(money|received|receipts?|income|revenue|sales|gross|takings|total in|collected|deposits?|pot|pool|budget)\b/i;
const NOT_PEOPLE = /\b(profit|total|sum|all|left|remaining|balance|subtotal|net|check|points|hours)\b/i;
const PAY_WORDS = /\b(gets?|pay(out|s|ment)?s?|share|amount|due|owed|receives|commission|to pay)\b/i;

export function guess(engine: Engine, cells: Map<Pos, string>, tabs: string[], program: Uint8Array): Book | null {
  const readBy = new Map<Pos, Pos[]>();
  for (const [at, text] of cells) {
    if (isFormula(text)) for (const from of engine.reads(program, at)) push(readBy, from, at);
  }
  const reach = (from: Pos): Set<Pos> => {
    const seen = new Set<Pos>();
    const queue = [from];
    for (let at = queue.pop(); at !== undefined; at = queue.pop()) {
      for (const next of readBy.get(at) ?? []) if (!seen.has(next)) seen.add(next), queue.push(next);
    }
    return seen;
  };

  let best: { at: Pos; score: number; reached: Set<Pos> } | null = null;
  for (const [at, text] of cells) {
    if (!isNumber(text) || text.includes("%") || text.includes("-")) continue;
    const reached = reach(at);
    if (!reached.size) continue;
    const named = MONEY_WORDS.test(labelOf(cells, at) ?? "") ? 1000 : 0;
    const score = named + reached.size;
    if (!best || score > best.score) best = { at, score, reached };
  }
  if (!best) return null;

  // People sit in one column: the one headed "Gets" or, failing that, the one
  // with the most named rows that move with the money.
  const columns = new Map<string, Pos[]>();
  for (const at of best.reached) {
    const label = labelOf(cells, at);
    const { tab, col } = split(at);
    if (label && !NOT_PEOPLE.test(label)) push(columns, `${tab}:${col}`, at);
  }
  const headed = (cellsIn: Pos[]) => {
    const { tab, col } = split(cellsIn[0]);
    return [...cells].some(([at, text]) => {
      const s = split(at);
      return s.tab === tab && s.col === col && !isFormula(text) && PAY_WORDS.test(text);
    });
  };
  const [column] = [...columns.values()].sort(
    (a, b) => Number(headed(b)) - Number(headed(a)) || b.length - a.length,
  );
  if (!column) return null;
  const names = namesOf(cells, column);
  return {
    cells,
    tabs,
    moneyIn: best.at,
    payouts: column.sort((a, b) => a - b).map((cell) => ({ cell, to: names.get(cell)! })),
    editors: new Map(),
  };
}

function push<K, V>(map: Map<K, V[]>, key: K, value: V): void {
  const list = map.get(key);
  if (list) list.push(value);
  else map.set(key, [value]);
}
