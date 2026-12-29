/** Finds the money cell and the people in a sheet nobody has marked yet. Words
 *  help, but the real test is to try it: what people get should move with the
 *  money and add up to it. */
import type { Book } from "./book.ts";
import { isFormula, isNumber, labelOf, namesOf } from "./book.ts";
import { split, type Pos } from "./cells.ts";
import { fromDollars, toDollars } from "./deal.ts";
import type { Engine, Value } from "./engine.ts";

const MONEY_WORDS = /\b(money|received|receipts?|income|revenue|sales|gross|takings|sold|total in|collected|deposits?|pot|pool|budget)\b/i;
const NOT_PEOPLE = /\b(profit|total|sum|all|left|remaining|balance|subtotal|net|check|points|hours)\b/i;
const PAY_WORDS = /\b(gets?|pa(id|y(out|s|ment)?s?)|share|amount|due|owed|receives|commission|to pay)\b/i;

const CENT = 0.01;
/** Number cells tried as the money, likeliest first. */
const MOST_TRIED = 12;

export function guess(engine: Engine, cells: Map<Pos, string>, tabs: string[], program: Uint8Array): Book | null {
  const reach = reacher(engine, cells, program);
  const hopefuls = [...cells]
    .filter(([, text]) => isNumber(text) && !/[%-]/.test(text))
    .map(([at, text]) => ({
      at,
      typed: Number(text),
      named: MONEY_WORDS.test(labelOf(cells, at) ?? ""),
      reached: reach(at),
    }))
    .filter(({ reached }) => reached.size > 0)
    .sort((a, b) => Number(b.named) - Number(a.named) || b.reached.size - a.reached.size)
    .slice(0, MOST_TRIED);

  let best: { at: Pos; people: Pos[]; score: number } | null = null;
  for (const { at, typed, named, reached } of hopefuls) {
    const money = typed > 0 ? typed : 100_000;
    const [once, thrice] = [money, money * 3].map((n) => engine.run(program, new Map([[at, fromDollars(n)]]), 0));
    for (const column of columnsOf(cells, reached)) {
      const people = withoutSubtotals(column, once, money);
      const [paid, paidLater] = [total(people, once), total(people, thrice)];
      const fits = paidLater > paid && paid <= money + CENT && paidLater <= money * 3 + CENT;
      const whole = fits && money - paid < CENT && money * 3 - paidLater < CENT;
      const score =
        (whole ? 4000 : 0) + (fits ? 2000 : 0) + (named ? 1500 : 0) + (headed(cells, column) ? 1000 : 0) + people.length;
      if (!best || score > best.score) best = { at, people, score };
    }
  }
  if (!best) return null;

  const names = namesOf(cells, best.people);
  return {
    cells,
    tabs,
    moneyIn: best.at,
    payouts: best.people.sort((a, b) => a - b).map((cell) => ({ cell, to: names.get(cell)! })),
    editors: new Map(),
  };
}

/** Finds every formula that a cell has a part in. */
function reacher(engine: Engine, cells: Map<Pos, string>, program: Uint8Array): (from: Pos) => Set<Pos> {
  const readBy = new Map<Pos, Pos[]>();
  for (const [at, text] of cells) {
    if (isFormula(text)) for (const from of engine.reads(program, at)) push(readBy, from, at);
  }
  return (from) => {
    const seen = new Set<Pos>();
    const queue = [from];
    for (let at = queue.pop(); at !== undefined; at = queue.pop()) {
      for (const next of readBy.get(at) ?? []) if (!seen.has(next)) seen.add(next), queue.push(next);
    }
    return seen;
  };
}

/** People sit in one column, on rows with their names. */
function columnsOf(cells: Map<Pos, string>, reached: Set<Pos>): Iterable<Pos[]> {
  const columns = new Map<string, Pos[]>();
  for (const at of reached) {
    const label = labelOf(cells, at);
    const { tab, col } = split(at);
    if (label && !NOT_PEOPLE.test(label)) push(columns, `${tab}:${col}`, at);
  }
  return columns.values();
}

/** Whether a column has a heading such as "Gets". */
function headed(cells: Map<Pos, string>, column: Pos[]): boolean {
  const { tab, col } = split(column[0]);
  return [...cells].some(([at, text]) => {
    const s = split(at);
    return s.tab === tab && s.col === col && !isFormula(text) && PAY_WORDS.test(text);
  });
}

function total(people: Pos[], values: Map<Pos, Value>): number {
  return people.reduce((sum, at) => {
    const value = values.get(at);
    return value?.kind === "number" ? sum + toDollars(value.n) : sum;
  }, 0);
}

/** Leaves out rows that count the same money twice, such as "After costs", when
 *  they are why a column comes to more than there is. */
function withoutSubtotals(column: Pos[], values: Map<Pos, Value>, money: number): Pos[] {
  let left = column;
  while (total(left, values) > money + CENT && left.length > 1) {
    const over = total(left, values) - money;
    const miss = (at: Pos) => Math.abs(over - total([at], values));
    const twice = left.reduce((a, b) => (miss(b) < miss(a) ? b : a));
    left = left.filter((at) => at !== twice);
  }
  return left.length > 1 ? left : column;
}

function push<K, V>(map: Map<K, V[]>, key: K, value: V): void {
  const list = map.get(key);
  if (list) list.push(value);
  else map.set(key, [value]);
}
