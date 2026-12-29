/** What is on the page, and everything a person can do to it. */
import { batch, computed, signal } from "@preact/signals";
import { isNumber, namesOf, peopleOf, type Book } from "./book.ts";
import { split, type Pos } from "./cells.ts";
import * as chain from "./chain.ts";
import { Trial, fromDollars, nice } from "./deal.ts";
import { Engine, plain, type Value } from "./engine.ts";
import testnet from "./generated/testnet.json" with { type: "json" };
import { guess } from "./guess.ts";
import { keyOf, openAccounts } from "./people.ts";
import { samples } from "./samples.ts";
import { signer, wallet } from "./wallet.ts";
import type { Workbook } from "./xlsx.ts";

export interface Live {
  address: string;
  state: chain.SheetState;
  /** The sheet as it stands on the network. */
  book: Book;
  /** A change waiting for people to agree. */
  proposal: { id: number; book: Book; agreed: string[] } | null;
}

export interface Payment {
  hash: string;
  /** Dollars that came in. */
  amount: number;
  /** Dollars each person was sent. */
  sent: Map<string, number>;
  /** The sheet it was paid by. */
  book: Book;
}

/** Stands for the publisher until their address is known. */
export const ME = "me";

const first = samples[0];

export const engine = signal<Engine | null>(null);
export const sampleId = signal<string | null>(first.id);
export const book = signal<Book>({
  cells: first.cells,
  moneyIn: first.moneyIn,
  payouts: first.payouts,
  tabs: ["Sheet1"],
  editors: new Map(),
});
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
/** Whether there is a sheet to show yet: a shared link takes a second to read. */
export const ready = signal(false);
export const payments = signal<Payment[]>([]);
/** Everyone who said yes to the change that has just taken hold. */
export const agreed = signal<string[] | null>(null);
/** How an opened workbook compares with the answers Excel saved in it. */
export const likeExcel = signal<{ same: number; formulas: number; frozen: number } | null>(null);
const reachWanted = signal(0);

const now = Math.floor(Date.now() / 1000);

export const built = computed(() => engine.value?.build(book.value.cells, book.value.tabs) ?? null);

/** The sheet as far as it can be worked out, broken cells and all. */
const program = computed(() => {
  const b = built.value;
  if (!b) return null;
  return b.ok ? b.program : engine.value!.salvage(book.value.cells, book.value.tabs);
});

const typed = computed(() => live.value?.state.inputs ?? new Map<Pos, bigint>());

export const values = computed<Map<Pos, Value>>(() => {
  if (!program.value) return new Map();
  const inputs = new Map(typed.value).set(book.value.moneyIn, fromDollars(amount.value));
  return engine.value!.run(program.value, inputs, now);
});

const trial = computed(() => {
  if (!program.value || !book.value.payouts.length) return null;
  return new Trial(engine.value!, program.value, book.value, typed.value, now);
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

/** Whether the sheet on the page could pay people. A falling share is only a warning. */
export const sound = computed(
  () => !!built.value?.ok && book.value.payouts.length > 0 && !deal.value?.troubles.some((t) => t.kind !== "falls"),
);

/** Whether the page shows something other than the sheet on the network. */
export const changed = computed(() => !!live.value && book.value !== live.value.book);

/** People with a say in a change whose keys this browser can use. */
const voters = computed(() => {
  const names = live.value ? peopleOf(live.value.book) : [];
  const said = new Set(live.value?.proposal?.book === book.value ? live.value.proposal.agreed : []);
  return names
    .map((name) => addresses.value.get(name)!)
    .filter((address) => !said.has(address))
    .flatMap((address) => {
      const key = keyOf(address);
      if (key) return [chain.keySigner(key)];
      return wallet.value?.signer.address === address ? [wallet.value.signer] : [];
    });
});

export const votes = computed(() => {
  const l = live.value;
  if (!l) return null;
  const pending = l.proposal?.book === book.value;
  return { yes: pending ? l.proposal!.agreed.length : 0, all: peopleOf(l.book).length, mine: voters.value.length };
});

export function setAmount(n: number): void {
  const wanted = Math.max(received.value, Math.min(1e10, Math.round(n * 100) / 100 || 0));
  if (wanted > reach.value) reachWanted.value = nice(wanted * 1.2);
  amount.value = wanted;
}

/** A next payment to suggest: about a tenth of the drawing. */
export const more = computed(() => nice(reach.value / 10));

/** Samples this visitor has put on the network, by the address they went to. */
const homes = new Map<string, string>();

/** Shows a sample, or where it lives once it has been published. Picking the one
 *  already on the page starts it afresh. */
export function openSample(id: string): void {
  const home = homes.get(id);
  if (home && home !== live.value?.address) {
    void openAddress(home);
    return;
  }
  const next = samples.find((s) => s.id === id)!;
  const { cells, moneyIn, payouts, retype } = next;
  show({ cells, moneyIn, payouts, tabs: ["Sheet1"], editors: new Map(retype.map((at) => [at, ME])) }, next.start);
  sampleId.value = id;
  selected.value = next.look;
}

function show(next: Book, start: number): void {
  batch(() => {
    book.value = next;
    addresses.value = new Map();
    live.value = null;
    payments.value = [];
    agreed.value = null;
    selected.value = null;
    sampleId.value = null;
    problem.value = null;
    likeExcel.value = null;
    tab.value = split(next.moneyIn).tab;
    reachWanted.value = 0;
    amount.value = start;
  });
  if (location.hash) history.pushState(null, "", location.pathname);
}

/** Opens somebody's own spreadsheet and marks the money in it as best it can. */
export function openWorkbook({ cells, tabs, same, formulas, frozen }: Workbook): void {
  const result = engine.value!.build(cells, tabs);
  const marked = result.ok ? guess(engine.value!, cells, tabs, result.program) : null;
  const next = marked ?? { cells, tabs, moneyIn: cells.keys().next().value ?? 0, payouts: [], editors: new Map() };
  show(next, 0);
  setAmount(Number(next.cells.get(next.moneyIn)) || reach.value * 0.6);
  selected.value = book.value.payouts[0]?.cell ?? null;
  likeExcel.value = { same, formulas, frozen: frozen.length };
}

/** Changes a cell. On a sheet that is live, a number someone may retype goes
 *  straight to the network; anything else becomes a change to agree on. */
export function edit(at: Pos, text: string): void {
  const sheet = live.value;
  if (sheet && !changed.value && sheet.book.editors.has(at) && isNumber(text)) {
    void retype(at, text);
    return;
  }
  const cells = new Map(book.value.cells);
  if (text === "") cells.delete(at);
  else cells.set(at, text);
  batch(() => {
    book.value = { ...book.value, cells };
    reachWanted.value = live.value ? amount.value : 0;
  });
}

function retype(at: Pos, text: string): Promise<void> {
  return work("Saving", async () => {
    const sheet = live.value!;
    const cells = new Map(book.value.cells).set(at, text);
    const result = engine.value!.build(new Map([[at, text]]), book.value.tabs);
    const value = result.ok ? engine.value!.run(result.program, new Map(), now).get(at) : undefined;
    if (value?.kind !== "number") throw new Error("Not a number");
    await chain.typeIn(await signer(), sheet.address, at, value.n);
    const state = await chain.readState(sheet.address);
    const next = { ...sheet.book, cells };
    batch(() => {
      book.value = next;
      live.value = { ...sheet, state, book: next };
    });
  }) as Promise<void>;
}

/** Lets a number be retyped later, by whoever puts the sheet on the network. */
export function toggleEditor(at: Pos): void {
  const editors = new Map(book.value.editors);
  if (!editors.delete(at)) editors.set(at, ME);
  book.value = { ...book.value, editors };
}

export function undo(): void {
  if (live.value) book.value = live.value.book;
}

export function markMoney(at: Pos): void {
  batch(() => {
    book.value = { ...book.value, moneyIn: at, payouts: book.value.payouts.filter((p) => p.cell !== at) };
  });
}

function nameFor(cells: Map<Pos, string>, payouts: Book["payouts"], at: Pos): string {
  const names = namesOf(cells, [...payouts.map((p) => p.cell), at]);
  return names.get(at) ?? `Person ${payouts.length + 1}`;
}

export function togglePayout(at: Pos): void {
  const { payouts, cells } = book.value;
  const rest = payouts.filter((p) => p.cell !== at);
  const next =
    rest.length < payouts.length
      ? rest
      : [...payouts, { cell: at, to: nameFor(cells, payouts, at) }];
  batch(() => {
    book.value = { ...book.value, payouts: next.sort((a, b) => a.cell - b.cell) };
  });
}

export function setAddress(name: string, address: string): void {
  const next = new Map(addresses.value);
  if (address) next.set(name, address);
  else next.delete(name);
  addresses.value = next;
}

async function work<T>(label: string, job: () => Promise<T>): Promise<T | undefined> {
  if (busy.value) return;
  busy.value = label;
  problem.value = null;
  try {
    return await job();
  } catch (error) {
    problem.value = error instanceof Error ? error.message : "Something went wrong. Try again";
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
    const made = await chain.publish(by, testnet.sheetHash, testnet.token, withAddresses(book.value, all, by.address));
    const state = await chain.readState(made.address);
    batch(() => {
      addresses.value = all;
      live.value = { address: made.address, state, book: book.value, proposal: null };
    });
    if (sampleId.value) homes.set(sampleId.value, made.address);
    history.pushState(null, "", `#${made.address}`);
  }) as Promise<void>;
}

/** The same book with people as addresses, as the contract keeps it. */
function withAddresses(from: Book, known: Map<string, string>, me: string): Book {
  return {
    ...from,
    payouts: from.payouts.map((p) => ({ ...p, to: known.get(p.to)! })),
    editors: new Map([...from.editors].map(([at, who]) => [at, who === ME ? me : who])),
  };
}

/** Asks everyone the sheet pays to accept what is on the page, and says yes for
 *  each person whose key is here. The last yes puts the change in place. */
export function askEveryone(): Promise<void> {
  return work("Asking", async () => {
    const sheet = live.value!;
    const [first, ...rest] = voters.value;
    if (!first) throw new Error("Only people it pays can ask");
    let id = sheet.proposal?.book === book.value ? sheet.proposal.id : 0;
    let others = [first, ...rest];
    if (!id) {
      const me = (await signer()).address;
      const known = new Map(addresses.value);
      const missing = people.value.filter((name) => !known.has(name));
      for (const [name, address] of await openAccounts(await signer(), missing)) known.set(name, address);
      id = await chain.propose(first, sheet.address, withAddresses(book.value, known, me));
      others = rest;
    }
    busy.value = "Agreeing";
    // The last yes does more work than the rest, so it goes alone.
    const last = others.pop();
    await Promise.all(others.map((by) => chain.agree(by, sheet.address, id, true)));
    if (last) await chain.agree(last, sheet.address, id);
    const names = peopleOf(sheet.book);
    await load(sheet.address);
    if (!live.value!.proposal) agreed.value = names;
  }) as Promise<void>;
}

/** Sends the money the slider asks for and lets the contract share it out. */
export function pay(): Promise<void> {
  return work("Paying", async () => {
    const sheet = live.value!;
    const more = amount.value - received.value;
    const units = BigInt(Math.round(more * 100)) * 10n ** BigInt(sheet.state.decimals - 2);
    const by = await signer();
    const receipt = await chain.payWithPlayMoney(by, testnet.playMoney, sheet.address, units);
    const all = await chain.settleRest(by, sheet.address, receipt);
    const names = new Map([...addresses.value].map(([name, address]) => [address, name]));
    const sent = new Map(
      [...all].map(([who, n]) => [names.get(who) ?? who, Number(n) / 10 ** sheet.state.decimals]),
    );
    const state = await chain.readState(sheet.address);
    batch(() => {
      live.value = { ...sheet, state };
      agreed.value = null;
      payments.value = [{ hash: receipt.hash, amount: more, sent, book: sheet.book }, ...payments.value];
      amount.value = Number(state.received) / 10 ** state.decimals;
    });
  }) as Promise<void>;
}

/** Shows a sheet straight from the network, with nothing kept anywhere else. */
export function openAddress(address: string): Promise<void> {
  return work("Opening", () => load(address)) as Promise<void>;
}

async function load(address: string): Promise<void> {
  const [onChain, state, proposal] = await Promise.all([
    chain.readSheet(address),
    chain.readState(address),
    chain.readProposal(address),
  ]);
  const known = new Map<string, string>();
  const current = withNames(onChain, known);
  for (const [at, n] of state.inputs) current.cells.set(at, plain(n));
  const next = proposal && { ...proposal, book: withNames(proposal.book, known) };
  const kept = live.value?.address === address ? payments.value : [];
  show(next?.book ?? current, Number(state.received) / 10 ** state.decimals);
  batch(() => {
    addresses.value = known;
    payments.value = kept;
    sampleId.value = [...homes].find(([, home]) => home === address)?.[0] ?? null;
    live.value = { address, state, book: current, proposal: next };
    selected.value ??= book.value.payouts[0].cell;
  });
  history.replaceState(null, "", `#${address}`);
}

/** Gives each address the name its row has, adding to those already known. */
function withNames(from: Book, known: Map<string, string>): Book {
  const names = namesOf(from.cells, from.payouts.map((p) => p.cell));
  const payouts = from.payouts.map(({ cell, to }) => {
    const had = [...known].find(([, address]) => address === to)?.[0];
    if (had) return { cell, to: had };
    const label = names.get(cell) ?? `Person ${known.size + 1}`;
    const name = known.has(label) ? `${label} ${to.slice(-4)}` : label;
    known.set(name, to);
    return { cell, to: name };
  });
  return { ...from, payouts };
}
