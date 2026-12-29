/** Who signs: a throwaway testnet key kept in this browser, or Freighter. */
import { signal } from "@preact/signals";
import { Keypair, PASSPHRASE, keySigner, server, type Signer } from "./chain.ts";

const GUEST = "greenbar:guest";

export const wallet = signal<{ kind: "guest" | "freighter"; signer: Signer } | null>(null);

let opening: Promise<Signer> | null = null;

/** The signer in use, making and funding a guest key the first time. */
export function signer(): Promise<Signer> {
  if (wallet.value) return Promise.resolve(wallet.value.signer);
  opening ??= openGuest().finally(() => (opening = null));
  return opening;
}

async function openGuest(): Promise<Signer> {
  const saved = localStorage.getItem(GUEST);
  const key = saved ? Keypair.fromSecret(saved) : Keypair.random();
  // Testnet is wiped now and then, so a saved key may need its account again.
  const exists = saved && (await server.getAccount(key.publicKey()).catch(() => null));
  if (!exists) await server.fundAddress(key.publicKey());
  localStorage.setItem(GUEST, key.secret());
  const guest = keySigner(key);
  // Freighter may have been connected while the account was opening.
  wallet.value ??= { kind: "guest", signer: guest };
  return wallet.value.signer;
}

export async function connectFreighter(): Promise<void> {
  const freighter = await import("@stellar/freighter-api");
  if (!(await freighter.isConnected()).isConnected) throw new Error("Freighter is not installed");
  const { address, error } = await freighter.requestAccess();
  if (error || !address) throw new Error("Freighter said no");
  const network = await freighter.getNetwork();
  if (network.networkPassphrase !== PASSPHRASE) throw new Error("Switch Freighter to Testnet");
  wallet.value = {
    kind: "freighter",
    signer: {
      address,
      async sign(xdr) {
        const signed = await freighter.signTransaction(xdr, { networkPassphrase: PASSPHRASE, address });
        if (signed.error) throw new Error("Not signed");
        return signed.signedTxXdr;
      },
    },
  };
}

export function useGuest(): void {
  wallet.value = null;
}
