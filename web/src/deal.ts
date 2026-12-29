/** Tries a sheet on thousands of amounts before any money does. */
import { peopleOf, type Book } from "./book.ts";
import type { Pos } from "./cells.ts";
import { ONE, type Engine, type Value } from "./engine.ts";

export interface Deal {
  /** Amounts of money in, rising, in dollars. */
  amounts: number[];
  people: string[];
  /** What each person should have had by each amount: `shares[person][amount]`. */
  shares: number[][];
  troubles: Trouble[];
  /** How many amounts were tried. */
  tried: number;
}

export interface Trouble {
  /** The first amount that goes wrong, in dollars. */
  at: number;
  kind: "too-much" | "falls" | "fault";
  who?: string;
  /** How much too much, or how much a share falls by. */
  by?: number;
}

const DRAWN = 240;
const EVEN_STEPS = 2000;
/** The most money any trial looks at. */
const FARTHEST = 1e10;
/** Amounts a tenth apart, from a dollar to the farthest: enough to see where a deal stops changing. */
const LADDER = Array.from({ length: 243 }, (_, i) => Math.min(FARTHEST, cents(1.1 ** i)));
/** How far a share of the next dollar must move to count as a bend. */
const BEND = 1e-4;
/** Each bend is cut into this many pieces, again and again, down to a cent. */
const PIECES = 16;
const MOST_BENDS = 64;
const ROUNDS = 6;
/** A cent: a smaller fall is rounding. */
const CENT = ONE / 100n;
/** The network counts money in ten-millionths. */
const UNIT = ONE / 10n ** 7n;

type Row = bigint[] | { fault: string; who: string };

export function toDollars(n: bigint): number {
  return Number(n / 10n ** 12n) / 1e6;
}

export function fromDollars(n: number): bigint {
  return BigInt(Math.round(n * 1e4)) * 10n ** 14n;
}

export class Trial {
  private readonly people: string[];
  private readonly watched: Pos[];
  private readonly owner: number[];
  private readonly engine: Engine;
  private readonly program: Uint8Array;
  private readonly book: Book;
  private readonly inputs: Map<Pos, bigint>;
  private readonly now: number;

  constructor(engine: Engine, program: Uint8Array, book: Book, inputs: Map<Pos, bigint>, now: number) {
    this.engine = engine;
    this.program = program;
    this.book = book;
    this.inputs = inputs;
    this.now = now;
    this.people = peopleOf(book);
    this.watched = book.payouts.map((p) => p.cell);
    this.owner = book.payouts.map((p) => this.people.indexOf(p.to));
  }

  /** Each person's total for each amount, or the fault that spoils it. */
  private shares(amounts: number[]): Row[] {
    return this.engine
      .sweep(this.program, this.inputs, this.now, this.book.moneyIn, amounts.map(fromDollars), this.watched)
      .map((row) => {
        const totals = this.people.map(() => 0n);
        for (const [i, value] of row.entries()) {
          if (value.kind !== "number") return { fault: faultOf(value), who: this.people[this.owner[i]] };
          totals[this.owner[i]] += value.n;
        }
        return totals;
      });
  }

  /** How far to draw: past the last bend, with everyone paid something. */
  reach(): number {
    const rows = this.shares(LADDER);
    const all = rows.findIndex((row) => Array.isArray(row) && row.every((n) => n > 0n));
    const bends = bendsIn(LADDER, rows).map((bend) => bend.at);
    // A deal that never settles, such as a curve, has no last bend.
    const last = Math.max(0, ...bends.filter((i) => i < LADDER.length - 2));
    const settles = !bends.includes(LADDER.length - 2);
    const far = Math.max(1000, LADDER[Math.max(0, all)] * 1.5, settles ? LADDER[last] * 1.35 : 0);
    return nice(Math.min(far, FARTHEST));
  }

  run(reach: number): Deal {
    const seen = new Map<number, Row>();
    const look = (amounts: number[]) => {
      const fresh = [...new Set(amounts)].filter((n) => !seen.has(n));
      this.shares(fresh).forEach((row, i) => seen.set(fresh[i], row));
    };
    look([...evenly(reach, EVEN_STEPS), ...LADDER, ...this.edges()]);
    let tried = rising(seen.keys());
    let rows = tried.map((n) => seen.get(n)!);
    for (let round = 0; round < ROUNDS; round++) {
      const wide = bendsIn(tried, rows)
        .flatMap(({ at, size }) => [{ from: at - 1, size }, { from: at, size }])
        .filter(({ from }) => tried[from + 1] - tried[from] > 0.015)
        .sort((a, b) => b.size - a.size)
        .slice(0, MOST_BENDS * 2);
      if (!wide.length) break;
      look(wide.flatMap(({ from }) => between(tried[from], tried[from + 1])));
      tried = rising(seen.keys());
      rows = tried.map((n) => seen.get(n)!);
    }
    const troubles = new Map<string, Trouble>();
    const note = (t: Trouble) => {
      const key = `${t.kind}:${t.who ?? ""}`;
      if (!troubles.has(key)) troubles.set(key, t);
    };
    let before: bigint[] | null = null;
    for (const [i, row] of rows.entries()) {
      if (!Array.isArray(row)) {
        note({ at: tried[i], kind: "fault", who: row.who });
        before = null;
        continue;
      }
      // Counted as the contract counts it: whole units, and nobody pays in.
      const out = row.reduce((sum, n) => sum + (n > 0n ? n / UNIT : 0n), 0n);
      const over = out * UNIT - fromDollars(tried[i]);
      if (over > 0n) note({ at: tried[i], kind: "too-much", by: toDollars(over) });
      for (const [p, share] of row.entries()) {
        const fall = before ? before[p] - share : 0n;
        if (fall > CENT) note({ at: tried[i], kind: "falls", who: this.people[p], by: toDollars(fall) });
      }
      before = row;
    }
    const amounts = evenly(reach, DRAWN);
    const drawn = this.shares(amounts);
    return {
      amounts,
      people: this.people,
      shares: this.people.map((_, p) => drawn.map((row) => (Array.isArray(row) ? toDollars(row[p]) : 0))),
      troubles: [...troubles.values()].sort((a, b) => a.at - b.at),
      tried: tried.length,
    };
  }

  /** Deals break at their own numbers, so try just below, at and above each. */
  private edges(): number[] {
    const found: number[] = [];
    for (const text of this.book.cells.values()) {
      for (const [word] of text.replace(/\$?[A-Z]{1,3}\$?\d+/g, "").matchAll(/\d+(\.\d+)?/g)) {
        const n = Number(word);
        if (n >= 1 && n < FARTHEST) found.push(cents(n - 0.01), cents(n), cents(n + 0.01));
      }
    }
    return found;
  }
}

/** Places where somebody's share of the next dollar changes, or a fault starts or ends. */
function bendsIn(amounts: number[], rows: Row[]): { at: number; size: number }[] {
  const slopes = (i: number): number[] | null => {
    const [a, b] = [rows[i], rows[i + 1]];
    if (!Array.isArray(a) || !Array.isArray(b)) return null;
    return a.map((n, p) => toDollars(b[p] - n) / (amounts[i + 1] - amounts[i]));
  };
  const bends: { at: number; size: number }[] = [];
  let before = rows.length > 1 ? slopes(0) : null;
  for (let i = 1; i < amounts.length - 1; i++) {
    const after = slopes(i);
    if (before && after) {
      const turn = Math.max(...after.map((s, p) => Math.abs(s - before![p])));
      if (turn > BEND) bends.push({ at: i, size: turn * (amounts[i + 1] - amounts[i - 1]) });
    } else if (before || after) bends.push({ at: i, size: Infinity });
    before = after;
  }
  return bends;
}

function between(from: number, to: number): number[] {
  return Array.from({ length: PIECES - 1 }, (_, i) => cents(from + ((to - from) * (i + 1)) / PIECES));
}

function rising(amounts: Iterable<number>): number[] {
  return [...amounts].sort((a, b) => a - b);
}

function cents(n: number): number {
  return Math.round(n * 100) / 100;
}

function faultOf(value: Value): string {
  return value.kind === "fault" ? value.label : "not a number";
}

function evenly(reach: number, steps: number): number[] {
  return Array.from({ length: steps + 1 }, (_, i) => cents((reach * i) / steps));
}

/** Rounds up to 1, 1.5, 2, 3, 4, 5 or 8 times a power of ten. */
export function nice(n: number): number {
  const power = 10 ** Math.floor(Math.log10(n));
  return ([1, 1.5, 2, 3, 4, 5, 8, 10].find((m) => m * power >= n) ?? 10) * power;
}
