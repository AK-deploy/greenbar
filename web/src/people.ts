/** Test people: accounts made for names that have no address yet. */
import { Asset, Operation } from "@stellar/stellar-sdk";
import { Keypair, send, type Signer } from "./chain.ts";
import testnet from "./generated/testnet.json" with { type: "json" };

const [code, issuer] = testnet.asset.split(":");
export const playDollars = new Asset(code, issuer);

const KEYS = "greenbar:people";

/** A transaction carries at most 20 signatures, and the payer's is one of them. */
const AT_ONCE = 19;

/** Opens accounts able to hold play dollars. */
export async function fund(signer: Signer, keys: Keypair[]): Promise<void> {
  for (let i = 0; i < keys.length; i += AT_ONCE) {
    const some = keys.slice(i, i + AT_ONCE);
    const operations = some.flatMap((key) => [
      Operation.createAccount({ destination: key.publicKey(), startingBalance: "3" }),
      Operation.changeTrust({ asset: playDollars, source: key.publicKey() }),
    ]);
    await send(signer, operations, some);
  }
}

/** Opens an account for each name and keeps the keys in this browser. */
export async function openAccounts(signer: Signer, names: string[]): Promise<Map<string, string>> {
  const keys = new Map(names.map((name) => [name, Keypair.random()]));
  await fund(signer, [...keys.values()]);
  const saved = JSON.parse(localStorage.getItem(KEYS) ?? "{}");
  for (const key of keys.values()) saved[key.publicKey()] = key.secret();
  localStorage.setItem(KEYS, JSON.stringify(saved));
  return new Map([...keys].map(([name, key]) => [name, key.publicKey()]));
}

/** The key of a test person made in this browser. */
export function keyOf(address: string): Keypair | null {
  const secret = JSON.parse(localStorage.getItem(KEYS) ?? "{}")[address];
  return secret ? Keypair.fromSecret(secret) : null;
}
