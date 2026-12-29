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
/** A cent: anything smaller is rounding. */
const CENT = ONE / 100n;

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
  private shares(amounts: bigint[]): (bigint[] | { fault: string; who: string })[] {
    return this.engine
      .sweep(this.program, this.inputs, this.now, this.book.moneyIn, amounts, this.watched)
      .map((row) => {
        const totals = this.people.map(() => 0n);
        for (const [i, value] of row.entries()) {
          if (value.kind !== "number") return { fault: faultOf(value), who: this.people[this.owner[i]] };
          totals[this.owner[i]] += value.n;
        }
        return totals;
      });
  }

  /** How far to look: until everyone is paid something, and then some. */
  reach(): number {
    for (let top = 1000; top < 1e10; top *= 2) {
      const [totals] = this.shares([fromDollars(top)]);
      if (!Array.isArray(totals)) continue;
      if (totals.every((n) => n > 0n)) return nice(top * 1.5);
    }
    return 1e6;
  }

  run(reach: number): Deal {
    const tried = [...new Set([...evenly(reach, EVEN_STEPS), ...this.edges(reach)])].sort((a, b) => a - b);
    const rows = this.shares(tried.map(fromDollars));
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
      const over = row.reduce((a, b) => a + b, 0n) - fromDollars(tried[i]);
      if (over > CENT) note({ at: tried[i], kind: "too-much", by: toDollars(over) });
      for (const [p, share] of row.entries()) {
        const fall = before ? before[p] - share : 0n;
        if (fall > CENT) note({ at: tried[i], kind: "falls", who: this.people[p], by: toDollars(fall) });
      }
      before = row;
    }
    const amounts = evenly(reach, DRAWN);
    const drawn = this.shares(amounts.map(fromDollars));
    return {
      amounts,
      people: this.people,
      shares: this.people.map((_, p) => drawn.map((row) => (Array.isArray(row) ? toDollars(row[p]) : 0))),
      troubles: [...troubles.values()].sort((a, b) => a.at - b.at),
      tried: tried.length,
    };
  }

  /** Deals break at their own numbers, so try just below, at and above each. */
  private edges(reach: number): number[] {
    const found = new Set<number>();
    for (const text of this.book.cells.values()) {
      for (const [word] of text.replace(/\$?[A-Z]{1,2}\$?\d+/g, "").matchAll(/\d+(\.\d+)?/g)) {
        const n = Number(word);
        if (n >= 1 && n <= reach) for (const step of [-0.01, 0, 0.01]) found.add(Math.round((n + step) * 100) / 100);
      }
    }
    return [...found];
  }
}

function faultOf(value: Value): string {
  return value.kind === "fault" ? value.label : "not a number";
}

function evenly(reach: number, steps: number): number[] {
  return Array.from({ length: steps + 1 }, (_, i) => Math.round((reach * i * 100) / steps) / 100);
}

/** Rounds up to 1, 1.5, 2, 3, 4, 5 or 8 times a power of ten. */
export function nice(n: number): number {
  const power = 10 ** Math.floor(Math.log10(n));
  return ([1, 1.5, 2, 3, 4, 5, 8, 10].find((m) => m * power >= n) ?? 10) * power;
}
