import { Account, Asset, Operation } from "@stellar/stellar-sdk";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Keypair, keySigner, pause, readState, send, server } from "../src/chain.ts";

const payer = Keypair.random();
const payment = () =>
  Operation.payment({ destination: Keypair.random().publicKey(), asset: Asset.native(), amount: "1" });
/** What the network's own failures look like: a bare object, not an `Error`. */
const failure = { code: -32603, message: "server is busy" };

beforeEach(() => {
  pause.ms = 0;
  vi.spyOn(server, "getAccount").mockImplementation(async () => new Account(payer.publicKey(), "7"));
});
afterEach(() => vi.restoreAllMocks());

test("a payment gets through a busy network, and only one payment is ever made", async () => {
  const handedIn: string[] = [];
  const answers = ["lost", "TRY_AGAIN_LATER", "PENDING"];
  vi.spyOn(server, "sendTransaction").mockImplementation(async (tx) => {
    handedIn.push(Buffer.from(tx.hash()).toString("hex"));
    const status = answers.shift()!;
    if (status === "lost") throw failure;
    return { status } as any;
  });
  const looks = [{ status: "NOT_FOUND" }, { status: "NOT_FOUND" }, failure, { status: "SUCCESS", ledger: 9 }];
  vi.spyOn(server, "getTransaction").mockImplementation(async () => {
    const look = looks.shift()!;
    if (look === failure) throw look;
    return look as any;
  });

  const receipt = await send(keySigner(payer), [payment()]);

  expect(receipt.ledger).toBe(9);
  expect(handedIn).toHaveLength(3);
  expect(new Set(handedIn)).toEqual(new Set([receipt.hash]));
});

test("a refused payment is reported and not handed in again", async () => {
  const hand = vi.spyOn(server, "sendTransaction").mockResolvedValue({ status: "ERROR" } as any);
  await expect(send(keySigner(payer), [payment()])).rejects.toThrow("Stellar refused it");
  expect(hand).toHaveBeenCalledTimes(1);
});

test("the network's own errors are told in words", async () => {
  vi.spyOn(server, "simulateTransaction").mockRejectedValue(failure);
  await expect(readState("CBTEBULZC4EYC45XXQXAY6AA4DTD4DR3G5FBGLCJRB45V2YHK6ZE3572")).rejects.toThrow("server is busy");
});
