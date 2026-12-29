import { expect, test } from "vitest";
import { fromA1, toA1 } from "../src/cells.ts";
import { guess } from "../src/guess.ts";
import { samples } from "../src/samples.ts";
import { readWorkbook, writeWorkbook } from "../src/xlsx.ts";
import { engine, program } from "./setup.ts";

test.each(samples.map((s) => [s.name, s] as const))("%s: the marks are found without help", (_, s) => {
  const found = guess(engine, s.cells, ["Sheet1"], program(s.cells))!;
  expect(toA1(found.moneyIn)).toBe(toA1(s.moneyIn));
  expect(found.payouts.map((p) => [toA1(p.cell), p.to])).toEqual(s.payouts.map((p) => [toA1(p.cell), p.to]));
});

test("two people with the same role stay two people", () => {
  const tips = samples.find((s) => s.id === "tips")!;
  const found = guess(engine, tips.cells, ["Sheet1"], program(tips.cells))!;
  expect(new Set(found.payouts.map((p) => p.to)).size).toBe(4);
});

test.each(samples.map((s) => [s.name, s] as const))("%s survives a trip through an Excel file", (_, s) => {
  const values = engine.run(program(s.cells), new Map(), 1_798_000_000);
  const back = readWorkbook(engine, writeWorkbook(s.cells, ["Sheet1"], values).buffer as ArrayBuffer);
  expect(back.frozen).toEqual([]);
  expect(back.same).toBe(back.formulas);
  expect([...back.cells].sort()).toEqual([...s.cells].sort());
});

test("a formula the engine cannot run becomes Excel's last answer, and is reported", () => {
  const cells = new Map([[fromA1("A1"), "5"], [fromA1("A2"), '=TEXT(A1,"0.00")'], [fromA1("A3"), "=A1*2"]]);
  const values = new Map([
    [fromA1("A1"), { kind: "number", n: 5n * 10n ** 18n }],
    [fromA1("A2"), { kind: "text", t: "5.00" }],
    [fromA1("A3"), { kind: "number", n: 10n * 10n ** 18n }],
  ] as const);
  const book = readWorkbook(engine, writeWorkbook(cells, ["Sheet1"], new Map(values)).buffer as ArrayBuffer);
  expect(book.frozen.map(toA1)).toEqual(["A2"]);
  expect(book.cells.get(fromA1("A3"))).toBe("=A1*2");
});

test("a typo spoils its own cell and what needs it, and nothing else", () => {
  const cells = new Map([["A1", "10"], ["A2", "=banana("], ["A3", "=A1*2"], ["A4", "=A2+1"]].map(([at, text]) => [fromA1(at), text]));
  const values = engine.run(engine.salvage(cells, ["Sheet1"])!, new Map(), 0);
  expect(values.get(fromA1("A3"))).toEqual({ kind: "number", n: 20n * 10n ** 18n });
  expect(["A2", "A4"].map((at) => values.get(fromA1(at))?.kind)).toEqual(["fault", "fault"]);
});
