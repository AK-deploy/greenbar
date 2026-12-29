import { expect, test } from "vitest";
import { samples } from "../src/samples.ts";
import { sheet, tryOut } from "./setup.ts";

test.each(samples.map((s) => [s.name, s] as const))("%s has nothing wrong with it", (_, s) => {
  const deal = tryOut({ ...s, tabs: ["Sheet1"], editors: new Map() });
  expect(deal.troubles).toEqual([]);
  expect(deal.reach).toBeGreaterThan(s.start);
});

test("looks past the last tier of a deal", () => {
  const partner = samples.find((s) => s.id === "partner")!;
  // The tiers change at 50,000 and 200,000, and the referrer is capped from 250,000.
  expect(tryOut({ ...partner, tabs: ["Sheet1"], editors: new Map() }).reach).toBeGreaterThan(250_000);
});

test("finds a share that falls, to the cent", () => {
  // Past 2,500,000 the first person drops from half to 40%.
  const book = sheet({ B1: "0", B2: "=B1*IF(B1>2500000,40%,50%)", B3: "=B1-B2" }, { B2: "Ada", B3: "Ben" });
  expect(tryOut(book).troubles).toMatchObject([{ kind: "falls", who: "Ada", at: 2_500_000.01 }]);
});

test("finds a small fall at a number nobody typed", () => {
  // The step sits at 123,456.78 / 0.37 and is worth nine dollars, far less than one even step.
  const book = sheet({ B1: "0", B2: "=B1*50%-IF(B1*37%>123456.78,9,0)", B3: "=B1-B2" }, { B2: "Ada", B3: "Ben" });
  const [trouble] = tryOut(book).troubles;
  expect(trouble).toMatchObject({ kind: "falls", who: "Ada" });
  expect(Math.abs(trouble.at - 123_456.78 / 0.37)).toBeLessThan(0.02);
});

test("finds a cent too much, which the contract would refuse", () => {
  const third = "=ROUND(B1/3,2)";
  const book = sheet({ B1: "0", B2: third, B3: third, B4: third }, { B2: "Ada", B3: "Ben", B4: "Cy" });
  expect(tryOut(book).troubles[0]).toMatchObject({ kind: "too-much" });
});

test("a share below nothing does not hide what the others are owed", () => {
  const book = sheet({ B1: "0", B2: "=B1*70%", B3: "=B1*60%", B4: "=B1-B2-B3" }, { B2: "Ada", B3: "Ben", B4: "Cy" });
  expect(tryOut(book).troubles.some((t) => t.kind === "too-much")).toBe(true);
});

test("finds trouble far beyond the drawing", () => {
  const book = sheet({ B1: "0", B2: "=IF(B1>4*10^9,B1*2,B1)" }, { B2: "Ada" });
  expect(tryOut(book).troubles).toMatchObject([{ kind: "too-much" }]);
});

test("names the cell's person when a formula breaks", () => {
  const book = sheet({ B1: "0", B2: "=IF(B1>5000,1/0,B1)" }, { B2: "Ada" });
  expect(tryOut(book).troubles[0]).toMatchObject({ kind: "fault", who: "Ada", at: 5000.01 });
});
