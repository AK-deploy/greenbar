import { expect, test } from "vitest";
import * as XLSX from "xlsx";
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

test("a file written by a script, with no saved answers, keeps its formulas", () => {
  const sheet: XLSX.WorkSheet = { A1: { t: "n", v: 40 }, B1: { t: "z", f: "A1*2" } as XLSX.CellObject, "!ref": "A1:B1" };
  const file = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(file, sheet, "Sheet1");
  const read = readWorkbook(engine, XLSX.write(file, { type: "array", bookType: "xlsx" }));
  expect(read.cells.get(fromA1("B1"))).toBe("=A1*2");
  expect(read.formulas).toBe(0);
});

test("somebody's own sheet: the money is the cell whose sum gets shared, and a subtotal is nobody", () => {
  const rows: [string, string][] = [
    ["A1", "Apple co-op"], ["A3", "Season"], ["B3", "96000"], ["B5", "Crates"], ["C5", "Paid"],
    ["A6", "Packing shed"], ["C6", "=MIN(B3*30%,SUM(B7:B8)*8)"],
    ["A7", "Hill Farm"], ["B7", "1240"], ["C7", "=C10*B7/SUM(B7:B8)"],
    ["A8", "Low Meadow"], ["B8", "860"], ["C8", "=C10*B8/SUM(B7:B8)"],
    ["A10", "After packing"], ["C10", "=B3-C6"],
  ];
  const cells = new Map(rows.map(([at, text]) => [fromA1(at), text]));
  const found = guess(engine, cells, ["Sheet1"], program(cells))!;
  expect(toA1(found.moneyIn)).toBe("B3");
  expect(found.payouts.map((p) => p.to)).toEqual(["Packing shed", "Hill Farm", "Low Meadow"]);
});
