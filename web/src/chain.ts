/** Everything the page says to Stellar. */
import {
  Account,
  Address,
  BASE_FEE,
  Keypair,
  Networks,
  Operation,
  SorobanDataBuilder,
  StrKey,
  type Transaction,
  TransactionBuilder,
  hash,
  rpc,
  xdr,
} from "@stellar/stellar-sdk";
import { Spec } from "@stellar/stellar-sdk/contract";
import type { Book } from "./book.ts";
import type { Pos } from "./cells.ts";
import spec from "./generated/spec.json" with { type: "json" };

export const PASSPHRASE = Networks.TESTNET;
export const server = new rpc.Server("https://soroban-testnet.stellar.org");

const sheetSpec = new Spec(spec.sheet);
const playSpec = new Spec(spec.playMoney);

/** Signs a transaction envelope and hands it back, as wallets do. */
export interface Signer {
  address: string;
  sign(xdr: string): Promise<string>;
}

export function keySigner(key: Keypair): Signer {
  return {
    address: key.publicKey(),
    async sign(envelope) {
      const tx = TransactionBuilder.fromXDR(envelope, PASSPHRASE);
      tx.sign(key);
      return tx.toXDR();
    },
  };
}

export interface Receipt {
  hash: string;
  ledger: number;
  /** What the call returned, if it was a contract call. */
  value?: xdr.ScVal;
  /** CPU instructions the network metered, from simulation. */
  instructions?: number;
}

export interface SheetState {
  token: string;
  decimals: number;
  received: bigint;
  paid: Map<string, bigint>;
  inputs: Map<Pos, bigint>;
  version: number;
}

const WORDS: Record<number, string> = {
  1: "A formula is broken",
  2: "Money in needs a plain number",
  3: "A payout is not a number",
  4: "Pays out more than came in",
  5: "Nobody is paid",
  6: "Not your cell",
  7: "Only people it pays",
  8: "Nothing to agree to",
  9: "Token not supported",
};

/** Turns a failed simulation into a few words. */
export function explain(error: string): string {
  const code = /Error\(Contract, #(\d+)\)/.exec(error)?.[1];
  return (code && WORDS[Number(code)]) || error.split("\n")[0].slice(0, 120);
}

/** The network's own errors arrive as bare objects. */
function asError(error: unknown): Error {
  if (error instanceof Error) return error;
  const said = (error as { message?: unknown } | null)?.message;
  return new Error(typeof said === "string" && said ? said : "Stellar did not answer");
}

export const pause = { ms: 700 };
const wait = () => new Promise((done) => setTimeout(done, pause.ms));

/** Asks again when an answer goes missing. Asking twice changes nothing on the network. */
async function steady<T>(question: () => Promise<T>, tries = 5): Promise<T> {
  for (let left = tries - 1; ; left--) {
    try {
      return await question();
    } catch (error) {
      if (left <= 0) throw asError(error);
      await wait();
    }
  }
}

/** Seconds the network has to take a transaction. After that it never will. */
const GOOD_FOR = 60;

/** Hands in a signed transaction and waits to hear what became of it. The same
 *  signed transaction can be handed in again, because it only ever counts once. */
async function deliver(signed: Transaction): Promise<{ hash: string; ledger: number; value?: xdr.ScVal }> {
  const hash = toHex(signed.hash());
  const ends = Date.now() + (GOOD_FOR + 10) * 1000;
  for (let taken = false; Date.now() < ends; await wait()) {
    if (!taken) {
      const sent = await server.sendTransaction(signed).catch(() => null);
      if (sent?.status === "ERROR") throw new Error("Stellar refused it. Try again");
      taken = sent?.status === "PENDING" || sent?.status === "DUPLICATE";
    }
    const found = await server.getTransaction(hash).catch(() => null);
    if (found?.status === "SUCCESS") return { hash, ledger: found.ledger, value: found.returnValue };
    if (found?.status === "FAILED") throw new Error("The transaction failed");
  }
  throw new Error("Stellar was too busy. Try again");
}

/** Room for a call that runs after others have changed the same entry. */
const SLACK = { instructions: 3_000_000, bytes: 4_000, fee: 1_000_000 };

export async function send(
  signer: Signer,
  operations: xdr.Operation[],
  also: Keypair[] = [],
  slack = false,
  data?: xdr.SorobanTransactionData,
): Promise<Receipt> {
  const account = await steady(() => server.getAccount(signer.address));
  const builder = new TransactionBuilder(account, {
    fee: String(Number(BASE_FEE) * 100),
    networkPassphrase: PASSPHRASE,
  }).setTimeout(GOOD_FOR);
  for (const op of operations) builder.addOperation(op);
  if (data) builder.setSorobanData(data);
  let tx = builder.build();
  let instructions: number | undefined;
  if (operations.length === 1 && isContractCall(tx.operations[0].type)) {
    const simulation = await steady(() => server.simulateTransaction(tx));
    if (rpc.Api.isSimulationError(simulation)) throw new Error(explain(simulation.error));
    const { resources, resourceFee } = simulation.transactionData.build();
    instructions = Number(resources.instructions);
    if (slack) {
      simulation.transactionData
        .setResources(
          instructions + SLACK.instructions,
          Number(resources.diskReadBytes) + SLACK.bytes,
          Number(resources.writeBytes) + SLACK.bytes,
        )
        .setResourceFee((BigInt(resourceFee) + BigInt(SLACK.fee)).toString());
      simulation.minResourceFee = (BigInt(simulation.minResourceFee) + BigInt(SLACK.fee)).toString();
    }
    tx = rpc.assembleTransaction(tx, simulation).build();
  }
  for (const key of also) tx.sign(key);
  const signed = TransactionBuilder.fromXDR(await signer.sign(tx.toXDR()), PASSPHRASE) as Transaction;
  return { ...(await deliver(signed)), instructions };
}

function isContractCall(type: string): boolean {
  return type === "invokeHostFunction" || type === "extendFootprintTtl";
}

/** Runs a contract call without sending it. */
async function simulate(operation: xdr.Operation): Promise<xdr.ScVal> {
  const reader = new Account(StrKey.encodeEd25519PublicKey(new Uint8Array(32)), "0");
  const tx = new TransactionBuilder(reader, { fee: BASE_FEE, networkPassphrase: PASSPHRASE })
    .addOperation(operation)
    .setTimeout(GOOD_FOR)
    .build();
  const simulation = await steady(() => server.simulateTransaction(tx));
  if (rpc.Api.isSimulationError(simulation)) throw new Error(explain(simulation.error));
  return simulation.result!.retval;
}

/** Pays rent for a contract's code, which all its copies share. */
export function keepCode(signer: Signer, wasmHash: string, ledgers: number): Promise<Receipt> {
  const code = xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash: fromHex(wasmHash) as Buffer }));
  const data = new SorobanDataBuilder().setReadOnly([code]).build();
  return send(signer, [Operation.extendFootprintTtl({ extendTo: ledgers })], [], false, data);
}

async function ask(contract: string, method: string, args: object): Promise<unknown> {
  const answer = await simulate(call(contract, sheetSpec, method, args));
  return unwrap(sheetSpec.funcResToNative(method, answer));
}

/** Who may make more of an asset. */
export async function adminOf(token: string): Promise<string> {
  const admin = await simulate(Operation.invokeContractFunction({ contract: token, function: "admin", args: [] }));
  return Address.fromScVal(admin).toString();
}

/** Contract functions that can fail return a `Result` object. */
function unwrap(value: unknown): unknown {
  return value && typeof value === "object" && "unwrap" in value
    ? (value as { unwrap(): unknown }).unwrap()
    : value;
}

function call(contract: string, spec: Spec, method: string, args: object): xdr.Operation {
  return Operation.invokeContractFunction({
    contract,
    function: method,
    args: spec.funcArgsToScVals(method, args),
  });
}

function toContract(book: Book): object {
  return {
    cells: [...book.cells].filter(([, text]) => text !== ""),
    tabs: book.tabs,
    money_in: book.moneyIn,
    payouts: book.payouts.map(({ cell, to }) => ({ cell, to })),
    editors: [...book.editors],
  };
}

function fromContract(sheet: any): Book {
  return {
    cells: new Map([...sheet.cells].map(([at, text]: [number, unknown]) => [at, String(text)])),
    tabs: sheet.tabs.map(String),
    moneyIn: sheet.money_in,
    payouts: sheet.payouts.map((p: any) => ({ cell: p.cell, to: String(p.to) })),
    editors: new Map([...sheet.editors].map(([at, who]: [number, unknown]) => [at, String(who)])),
  };
}

/** Puts a new sheet on the network and returns its address. */
export async function publish(
  signer: Signer,
  wasmHash: string,
  token: string,
  book: Book,
): Promise<Receipt & { address: string }> {
  const salt = crypto.getRandomValues(new Uint8Array(32));
  const receipt = await send(signer, [
    Operation.createCustomContract({
      address: Address.fromString(signer.address),
      wasmHash: fromHex(wasmHash),
      salt,
      constructorArgs: sheetSpec.funcArgsToScVals("__constructor", { token, sheet: toContract(book) }),
    }),
  ]);
  return { ...receipt, address: Address.fromScVal(receipt.value!).toString() };
}

export async function readSheet(address: string): Promise<Book> {
  return fromContract(await ask(address, "sheet", {}));
}

export async function readState(address: string): Promise<SheetState> {
  const s = (await ask(address, "state", {})) as any;
  return {
    token: String(s.token),
    decimals: s.decimals,
    received: BigInt(s.received),
    paid: new Map([...s.paid].map(([who, n]: [unknown, bigint]) => [String(who), BigInt(n)])),
    inputs: new Map([...s.inputs].map(([at, n]: [number, bigint]) => [at, BigInt(n)])),
    version: s.version,
  };
}

/** Every cell as the contract itself works it out. */
export async function readValues(address: string, received: bigint): Promise<Map<Pos, unknown>> {
  const values = (await ask(address, "values", { received })) as [number, any][];
  return new Map([...values].map(([at, v]) => [at, v.values?.[0]]));
}

export function pay(signer: Signer, sheet: string, amount: bigint): Promise<Receipt> {
  return send(signer, [call(sheet, sheetSpec, "pay", { from: signer.address, amount })]);
}

/** A sheet pays this many people in one transaction, and the rest in the next. */
export const PAID_AT_ONCE = 30;

/** Carries on paying a long list until nobody is left. */
export async function settleRest(signer: Signer, sheet: string, first: Receipt): Promise<Map<string, bigint>> {
  const all = sentBy(first);
  for (let last = all.size; last === PAID_AT_ONCE; ) {
    const more = sentBy(await settle(signer, sheet));
    for (const [who, n] of more) all.set(who, (all.get(who) ?? 0n) + n);
    last = more.size;
  }
  return all;
}

export function settle(signer: Signer, sheet: string): Promise<Receipt> {
  return send(signer, [call(sheet, sheetSpec, "settle", {})]);
}

export function typeIn(signer: Signer, sheet: string, cell: Pos, value: bigint): Promise<Receipt> {
  return send(signer, [call(sheet, sheetSpec, "type_in", { by: signer.address, cell, value })]);
}

export interface Proposal {
  id: number;
  book: Book;
  /** Addresses that have said yes. */
  agreed: string[];
}

export async function readProposal(address: string): Promise<Proposal | null> {
  const p = (await ask(address, "proposal", {})) as any;
  return p ? { id: p.id, book: fromContract(p.sheet), agreed: p.agreed.map(String) } : null;
}

/** Suggests a new sheet and says yes to it. Returns the suggestion's number. */
export async function propose(signer: Signer, sheet: string, book: Book): Promise<number> {
  const args = { by: signer.address, sheet: toContract(book) };
  const receipt = await send(signer, [call(sheet, sheetSpec, "propose", args)]);
  return Number(unwrap(sheetSpec.funcResToNative("propose", receipt.value!)));
}

/** Says yes. `crowded` leaves room for others doing the same at this moment. */
export function agree(signer: Signer, sheet: string, id: number, crowded = false): Promise<Receipt> {
  return send(signer, [call(sheet, sheetSpec, "agree", { by: signer.address, id })], [], crowded);
}

/** Makes play dollars at the sheet's address and shares them out, in one transaction. */
export function payWithPlayMoney(
  signer: Signer,
  playMoney: string,
  sheet: string,
  amount: bigint,
): Promise<Receipt> {
  return send(signer, [call(playMoney, playSpec, "pay", { sheet, amount })]);
}

/** Who was paid what by a `pay` or `settle` transaction. */
export function sentBy(receipt: Receipt): Map<string, bigint> {
  const sent = unwrap(sheetSpec.funcResToNative("settle", receipt.value!)) as [unknown, bigint][];
  return new Map([...sent].map(([who, n]) => [String(who), BigInt(n)]));
}

/** A new testnet wallet that lives only as long as the page wants it to. */
export async function throwaway(): Promise<{ key: Keypair; signer: Signer }> {
  const key = Keypair.random();
  await server.fundAddress(key.publicKey());
  return { key, signer: keySigner(key) };
}

export function fromHex(hex: string): Uint8Array {
  return Uint8Array.from(hex.match(/../g)!, (b) => parseInt(b, 16));
}

export function toHex(bytes: Uint8Array): string {
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export { Keypair, hash, xdr };
