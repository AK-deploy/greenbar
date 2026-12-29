/**
 * Pays a crowd from one sheet on testnet and counts the transactions it takes.
 *
 *   node scripts/scale.ts [people]
 */
import { fromA1 } from "../src/cells.ts";
import * as chain from "../src/chain.ts";
import testnet from "../src/generated/testnet.json" with { type: "json" };
import { fund } from "../src/people.ts";

const count = Number(process.argv[2] ?? 100);
const { signer } = await chain.throwaway();
const people = Array.from({ length: count }, () => chain.Keypair.random());
await fund(signer, people);

// An equal split, with a formula for each person.
const cells = new Map([[fromA1("A1"), "0"]]);
const payouts = people.map((key, i) => {
  const cell = fromA1(`B${i + 1}`);
  cells.set(cell, `=ROUNDDOWN($A$1/${count},2)`);
  return { cell, to: key.publicKey() };
});
const book = { cells, tabs: ["Sheet1"], moneyIn: fromA1("A1"), payouts, editors: new Map() };
const sheet = await chain.publish(signer, testnet.sheetHash, testnet.token, book);
console.log("sheet", sheet.address);

let paid = await chain.payWithPlayMoney(signer, testnet.playMoney, sheet.address, 1_000_000n * 10n ** 7n);
for (;;) {
  const sent = chain.sentBy(paid).size;
  console.log(`${sent} paid, ${(paid.instructions! / 1e6).toFixed(1)}M instructions, ${paid.hash}`);
  if (sent < chain.PAID_AT_ONCE) break;
  paid = await chain.settle(signer, sheet.address);
}
