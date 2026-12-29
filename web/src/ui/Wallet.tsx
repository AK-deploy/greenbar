import { shortAddress } from "../format.ts";
import { problem } from "../state.ts";
import { connectFreighter, useGuest, wallet } from "../wallet.ts";
import { Icon } from "./icons.tsx";

export function Wallet() {
  const w = wallet.value;
  const other = w?.kind === "freighter";
  const swap = () => (other ? useGuest() : connectFreighter().catch((e: Error) => (problem.value = e.message)));
  return (
    <button class="wallet" title={other ? "Use a guest wallet" : "Use Freighter"} onClick={swap}>
      <i />Testnet
      <span><Icon name="key" size={18} />{w ? shortAddress(w.signer.address) : "Guest"}</span>
    </button>
  );
}
