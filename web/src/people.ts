/** Test people: accounts made for names that have no address yet. */
import { Asset, Operation } from "@stellar/stellar-sdk";
import { Keypair, send, type Signer } from "./chain.ts";
import testnet from "./generated/testnet.json" with { type: "json" };

const [code, issuer] = testnet.asset.split(":");
export const playDollars = new Asset(code, issuer);

const KEYS = "greenbar:people";

/** Opens an account for each name, able to hold play dollars, in one transaction. */
export async function openAccounts(signer: Signer, names: string[]): Promise<Map<string, string>> {
  const keys = new Map(names.map((name) => [name, Keypair.random()]));
  if (!keys.size) return new Map();
  await send(
    signer,
    [...keys.values()].flatMap((key) => [
      Operation.createAccount({ destination: key.publicKey(), startingBalance: "5" }),
      Operation.changeTrust({ asset: playDollars, source: key.publicKey() }),
    ]),
    [...keys.values()],
  );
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
