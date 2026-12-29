/**
 * Sets Greenbar up on Stellar testnet and writes down what it made.
 *
 * Needs ISSUER_SECRET and DEPLOYER_SECRET in `.env`; `--new-keys` makes them.
 */
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { Address, Asset, Keypair, Operation, nativeToScVal, scValToNative } from "@stellar/stellar-sdk";
import { readTsv, type Book } from "../src/book.ts";
import { fromA1 } from "../src/cells.ts";
import * as chain from "../src/chain.ts";

const root = new URL("../../", import.meta.url);
const envFile = new URL(".env", root);
if (process.argv.includes("--new-keys") && !existsSync(envFile)) {
  const line = (name: string) => `${name}=${Keypair.random().secret()}\n`;
  writeFileSync(envFile, line("ISSUER_SECRET") + line("DEPLOYER_SECRET"), { mode: 0o600 });
}
process.loadEnvFile(envFile);

const issuer = Keypair.fromSecret(process.env.ISSUER_SECRET!);
const deployer = Keypair.fromSecret(process.env.DEPLOYER_SECRET!);
const by = chain.keySigner(deployer);
const log = (what: string, r: { hash: string; instructions?: number }, id = "") =>
  console.log(what.padEnd(22), r.hash, id, r.instructions ? `${(r.instructions / 1e6).toFixed(1)}M instructions` : "");

await Promise.all(
  [issuer, deployer].map((k) =>
    chain.server.getAccount(k.publicKey()).catch(() => chain.server.fundAddress(k.publicKey())),
  ),
);

const dollars = new Asset("PLAYUSD", issuer.publicKey());
const token = dollars.contractId(chain.PASSPHRASE);
if (!(await chain.server.getContractInstance(token).catch(() => null))) {
  log("asset contract", await chain.send(by, [Operation.createStellarAssetContract({ asset: dollars })]), token);
}

async function upload(name: string): Promise<string> {
  const wasm = new Uint8Array(readFileSync(new URL(`target/wasm32v1-none/release/${name}.wasm`, root)));
  const receipt = await chain.send(by, [Operation.uploadContractWasm({ wasm })]);
  const id = chain.toHex(scValToNative(receipt.value!));
  log(`upload ${name}`, receipt, id);
  return id;
}
const sheetHash = await upload("greenbar_sheet");
const DAY = 17_280;
log("rent for the code, 120 days", await chain.keepCode(by, sheetHash, 120 * DAY));

/** The play-money contract holds the right to make dollars; only the first run hands it over. */
const minter = await chain.adminOf(token);
const playMoney = minter === issuer.publicKey() ? await openMint() : minter;

async function openMint(): Promise<string> {
  const playHash = await upload("greenbar_play_money");
  const made = await chain.send(by, [
    Operation.createCustomContract({
      address: Address.fromString(by.address),
      wasmHash: chain.fromHex(playHash),
      constructorArgs: [Address.fromString(token).toScVal()],
    }),
  ]);
  const contract = Address.fromScVal(made.value!).toString();
  log("play money", made, contract);
  const args = [nativeToScVal(contract, { type: "address" })];
  const handed = await chain.send(chain.keySigner(issuer), [
    Operation.invokeContractFunction({ contract: token, function: "set_admin", args }),
  ]);
  log("hand over the mint", handed);
  return contract;
}

/** Opens accounts that can hold play dollars, all in one transaction. */
const names = ["agent", "sales", "bank", "investors", "crew", "director", "actor", "producer"];
const people = Object.fromEntries(names.map((n) => [n, Keypair.random()]));
const keys = Object.values(people);
log(
  "open eight accounts",
  await chain.send(
    by,
    keys.flatMap((k) => [
      Operation.createAccount({ destination: k.publicKey(), startingBalance: "3" }),
      Operation.changeTrust({ asset: dollars, source: k.publicKey() }),
    ]),
    keys,
  ),
);

const pays: [string, string][] = [
  ["E6", "agent"], ["E7", "sales"], ["E8", "bank"], ["E9", "investors"], ["E10", "crew"],
  ["E13", "investors"], ["E14", "director"], ["E15", "actor"], ["E16", "producer"],
];
const film: Book = {
  cells: readTsv(readFileSync(new URL("samples/film.tsv", root), "utf8")),
  tabs: ["Sheet1"],
  moneyIn: fromA1("B3"),
  payouts: pays.map(([cell, who]) => ({ cell: fromA1(cell), to: people[who].publicKey() })),
  editors: new Map(),
};
const live = await chain.publish(by, sheetHash, token, film);
log("publish the film", live, live.address);
const first = await chain.payWithPlayMoney(by, playMoney, live.address, 250_000n * 10n ** 7n);
log("pay in $250,000", first);
for (const [who, n] of chain.sentBy(first)) {
  console.log("  ", names.find((x) => people[x].publicKey() === who), Number(n) / 1e7);
}

writeFileSync(
  new URL("web/src/generated/testnet.json", root),
  JSON.stringify(
    {
      asset: `${dollars.code}:${dollars.issuer}`,
      token,
      playMoney,
      sheetHash,
      film: live.address,
      firstPayment: first.hash,
      people: Object.fromEntries(names.map((n) => [n, people[n].publicKey()])),
    },
    null,
    2,
  ) + "\n",
);
