/** What is on the page, and everything a person can do to it. */
import { batch, computed, signal } from "@preact/signals";
import { labelOf, peopleOf, type Book } from "./book.ts";
import { split, type Pos } from "./cells.ts";
import * as chain from "./chain.ts";
import { Trial, fromDollars, nice } from "./deal.ts";
import { Engine, type Value } from "./engine.ts";
import testnet from "./generated/testnet.json" with { type: "json" };
import { guess } from "./guess.ts";
import { openAccounts } from "./people.ts";
import { samples } from "./samples.ts";
import { signer } from "./wallet.ts";

export interface Live {
  address: string;
  state: chain.SheetState;
  /** The transaction that made the sheet, when this page made it. */
  made?: string;
}

export interface Payment {
  hash: string;
  /** Dollars that came in. */
  amount: number;
  /** Dollars each person was sent. */
  sent: Map<string, number>;
  instructions?: number;
}

const first = samples[0];

export const engine = signal<Engine | null>(null);
export const sampleId = signal<string | null>(first.id);
export const book = signal<Book>({ ...first, tabs: ["Sheet1"], editors: new Map() });
/** Stellar addresses for the names in the book, as far as they are known. */
export const addresses = signal<Map<string, string>>(new Map());
export const live = signal<Live | null>(null);
/** Dollars of money in, as far as the slider has been pulled. */
export const amount = signal(first.start);
export const tab = signal(0);
export const selected = signal<Pos | null>(first.look);
export const focusPerson = signal<string | null>(null);
export const busy = signal<string | null>(null);
export const problem = signal<string | null>(null);
export const payments = signal<Payment[]>([]);
const reachWanted = signal(0);

const now = Math.floor(Date.now() / 1000);

export const built = computed(() => engine.value?.build(book.value.cells, book.value.tabs) ?? null);

const typed = computed(() => live.value?.state.inputs ?? new Map<Pos, bigint>());

export const values = computed<Map<Pos, Value>>(() => {
  const b = built.value;
  if (!b?.ok) return new Map();
  const inputs = new Map(typed.value).set(book.value.moneyIn, fromDollars(amount.value));
  return engine.value!.run(b.program, inputs, now);
});

const trial = computed(() => {
  const b = built.value;
  if (!b?.ok || !book.value.payouts.length) return null;
  return new Trial(engine.value!, b.program, book.value, typed.value, now);
});

const reach = computed(() => Math.max(trial.value?.reach() ?? 1000, reachWanted.value));

export const deal = computed(() => trial.value?.run(reach.value) ?? null);

/** Dollars already received and shared out on the network. */
export const received = computed(() => {
  const s = live.value?.state;
  return s ? Number(s.received) / 10 ** s.decimals : 0;
});

/** Dollars each person has been paid on the network. */
export const paid = computed(() => {
  const s = live.value?.state;
  const names = new Map([...addresses.value].map(([name, address]) => [address, name]));
  return new Map([...(s?.paid ?? [])].map(([who, n]) => [names.get(who) ?? who, Number(n) / 10 ** s!.decimals]));
});

export const people = computed(() => peopleOf(book.value));

export function setAmount(n: number): void {
  const wanted = Math.max(received.value, Math.min(1e10, Math.round(n * 100) / 100 || 0));
  if (wanted > reach.value) reachWanted.value = nice(wanted * 1.2);
  amount.value = wanted;
}

export function openSample(id: string): void {
  const next = samples.find((s) => s.id === id)!;
  show({ ...next, cells: new Map(next.cells), tabs: ["Sheet1"], editors: new Map() }, next.start);
  sampleId.value = id;
  selected.value = next.look;
}

function show(next: Book, start: number): void {
  batch(() => {
    book.value = next;
    addresses.value = new Map();
    live.value = null;
    payments.value = [];
    selected.value = null;
    sampleId.value = null;
    problem.value = null;
    tab.value = split(next.moneyIn).tab;
    reachWanted.value = 0;
    amount.value = start;
  });
  if (location.hash) history.pushState(null, "", location.pathname);
}

/** Opens somebody's own spreadsheet and marks the money in it as best it can. */
export function openCells(cells: Map<Pos, string>, tabs: string[]): void {
  const result = engine.value!.build(cells, tabs);
  const marked = result.ok ? guess(engine.value!, cells, tabs, result.program) : null;
  show(marked ?? { cells, tabs, moneyIn: cells.keys().next().value ?? 0, payouts: [], editors: new Map() }, 0);
  setAmount(reach.value * 0.6);
}

/** Changes a cell. A sheet already on the network becomes a copy first. */
export function edit(at: Pos, text: string): void {
  const cells = new Map(book.value.cells);
  if (text === "") cells.delete(at);
  else cells.set(at, text);
  batch(() => {
    book.value = { ...book.value, cells };
    reachWanted.value = 0;
    forget();
  });
}

export function markMoney(at: Pos): void {
  batch(() => {
    book.value = { ...book.value, moneyIn: at, payouts: book.value.payouts.filter((p) => p.cell !== at) };
    forget();
  });
}

export function togglePayout(at: Pos): void {
  const { payouts, cells } = book.value;
  const rest = payouts.filter((p) => p.cell !== at);
  const next =
    rest.length < payouts.length
      ? rest
      : [...payouts, { cell: at, to: labelOf(cells, at) ?? `Person ${payouts.length + 1}` }];
  batch(() => {
    book.value = { ...book.value, payouts: next.sort((a, b) => a.cell - b.cell) };
    forget();
  });
}

export function setAddress(name: string, address: string): void {
  const next = new Map(addresses.value);
  if (address) next.set(name, address);
  else next.delete(name);
  addresses.value = next;
}

/** The page no longer shows what is on the network. */
function forget(): void {
  if (!live.value) return;
  live.value = null;
  payments.value = [];
  history.pushState(null, "", location.pathname);
}

async function work<T>(label: string, job: () => Promise<T>): Promise<T | undefined> {
  if (busy.value) return;
  busy.value = label;
  problem.value = null;
  try {
    return await job();
  } catch (error) {
    problem.value = error instanceof Error ? error.message : String(error);
  } finally {
    busy.value = null;
  }
}

/** Puts the sheet on Stellar. */
export function publish(): Promise<void> {
  return work("Wallet", async () => {
    const by = await signer();
    busy.value = "People";
    const known = addresses.value;
    const missing = people.value.filter((name) => !known.has(name));
    const all = new Map([...known, ...(await openAccounts(by, missing))]);
    busy.value = "Sheet";
    const { payouts } = book.value;
    const onChain = { ...book.value, payouts: payouts.map((p) => ({ ...p, to: all.get(p.to)! })) };
    const made = await chain.publish(by, testnet.sheetHash, testnet.token, onChain);
    const state = await chain.readState(made.address);
    batch(() => {
      addresses.value = all;
      live.value = { address: made.address, state, made: made.hash };
    });
    history.pushState(null, "", `#${made.address}`);
  }) as Promise<void>;
}

/** Sends the money the slider asks for and lets the contract share it out. */
export function pay(): Promise<void> {
  return work("Paying", async () => {
    const sheet = live.value!;
    const more = amount.value - received.value;
    const units = BigInt(Math.round(more * 100)) * 10n ** BigInt(sheet.state.decimals - 2);
    const receipt = await chain.payWithPlayMoney(await signer(), testnet.playMoney, sheet.address, units);
    const names = new Map([...addresses.value].map(([name, address]) => [address, name]));
    const sent = new Map(
      [...chain.sentBy(receipt)].map(([who, n]) => [names.get(who) ?? who, Number(n) / 10 ** sheet.state.decimals]),
    );
    const state = await chain.readState(sheet.address);
    batch(() => {
      live.value = { ...sheet, state };
      payments.value = [{ hash: receipt.hash, amount: more, sent, instructions: receipt.instructions }, ...payments.value];
      amount.value = Number(state.received) / 10 ** state.decimals;
    });
  }) as Promise<void>;
}

/** Shows a sheet straight from the network, with nothing kept anywhere else. */
export function openAddress(address: string): Promise<void> {
  return work("Opening", async () => {
    const [onChain, state] = await Promise.all([chain.readSheet(address), chain.readState(address)]);
    const known = new Map<string, string>();
    const payouts = onChain.payouts.map(({ cell, to }) => {
      const had = [...known].find(([, a]) => a === to)?.[0];
      if (had) return { cell, to: had };
      const label = labelOf(onChain.cells, cell) ?? `Person ${known.size + 1}`;
      const name = known.has(label) ? `${label} ${to.slice(-4)}` : label;
      known.set(name, to);
      return { cell, to: name };
    });
    const start = Number(state.received) / 10 ** state.decimals;
    show({ ...onChain, payouts }, start);
    batch(() => {
      addresses.value = known;
      live.value = { address, state };
    });
    history.replaceState(null, "", `#${address}`);
  }) as Promise<void>;
}
