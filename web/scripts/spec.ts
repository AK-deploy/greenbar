/** Saves the contracts' interfaces, so the page need not download the contracts. */
import { readFileSync, writeFileSync } from "node:fs";
import { Spec } from "@stellar/stellar-sdk/contract";

const read = (name: string) => {
  const wasm = readFileSync(new URL(`../../target/wasm32v1-none/release/${name}.wasm`, import.meta.url));
  return Spec.fromWasm(new Uint8Array(wasm)).entries.map((entry) => entry.toXDR("base64"));
};
const out = { sheet: read("greenbar_sheet"), playMoney: read("greenbar_play_money") };
writeFileSync(new URL("../src/generated/spec.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
