/**
 * Checks the engine against the answers Excel saved in real workbooks.
 *
 *   node scripts/excel-check.ts <folder of .xlsx files> [workers]
 *
 * Each formula is run on its own, on the values Excel had in the cells it reads,
 * and the result is compared with the one Excel stored beside the formula. Only
 * files last saved by Microsoft Excel count. Formulas that change with the clock
 * or by chance are left out.
 */
import { spawn } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import * as XLSX from "xlsx";
import { pos, type Pos } from "../src/cells.ts";
import { Engine, ONE, type Value } from "../src/engine.ts";

interface Tally {
  files: number;
  formulas: number;
  understood: number;
  same: number;
  /** Excel holds a number and the engine gives another one: the harmful kind. */
  otherNumber: number;
  shapes: Record<string, [understood: boolean, same: boolean]>;
  refused: Record<string, number>;
  wrong: string[];
}

const LARGEST_RANGE = 4096;
const VOLATILE = /\b(NOW|TODAY|RAND|RANDBETWEEN|RANDARRAY|OFFSET|INDIRECT|CELL|INFO)\s*\(/i;
const FAULTS: Record<number, string> = {
  0x07: "#DIV/0!", 0x0f: "#VALUE!", 0x17: "#REF!", 0x1d: "#NAME?", 0x24: "#NUM!", 0x2a: "#N/A",
};
const MAKE_FAULT: Record<string, string> = {
  "#DIV/0!": "=1/0", "#VALUE!": '="a"+1', "#REF!": "=INDEX(A1:A1,9)", "#NUM!": "=SQRT(-1)", "#N/A": "=IFS(FALSE,1)",
};

function asText(cell: XLSX.CellObject): string {
  switch (cell.t) {
    case "n": return String(cell.v);
    case "b": return cell.v ? "TRUE" : "FALSE";
    case "e": return MAKE_FAULT[FAULTS[cell.v as number]] ?? "=1/0";
    case "z": return "";
    default: return `'${cell.v ?? ""}`;
  }
}

/** The cells a formula names, as `[tab, top, left, bottom, right]`. */
function areas(formula: string, tab: number, tabs: string[]): number[][] | null {
  const bare = formula.replace(/"(?:[^"]|"")*"/g, '""');
  const found: number[][] = [];
  const ref = /(?:(?:'((?:[^']|'')+)'|([\p{L}\p{N}_.]+))!)?\$?([A-Z]{1,3})\$?(\d+)?(?::\$?([A-Z]{1,3})\$?(\d+)?)?(?![\p{L}\p{N}_.(])/gu;
  for (const m of bare.matchAll(ref)) {
    const name = m[1]?.replaceAll("''", "'") ?? m[2];
    const on = name === undefined ? tab : tabs.findIndex((t) => t.toLowerCase() === name.toLowerCase());
    if (on < 0) return null;
    const col = (c: string) => XLSX.utils.decode_col(c);
    if (!m[4] && !m[5]) continue;
    const [r1, c1] = [m[4] ? Number(m[4]) - 1 : 0, col(m[3])];
    const [r2, c2] = m[5] ? [m[6] ? Number(m[6]) - 1 : 1e6, col(m[5])] : [r1, c1];
    found.push([on, Math.min(r1, r2), Math.min(c1, c2), Math.max(r1, r2), Math.max(c1, c2)]);
  }
  return found;
}

function agrees(got: Value | undefined, want: XLSX.CellObject): boolean {
  if (!got) return false;
  switch (want.t) {
    case "n": {
      if (got.kind !== "number") return false;
      const [a, b] = [Number(got.n) / Number(ONE), want.v as number];
      return Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));
    }
    case "b": return got.kind === "logical" && got.b === want.v;
    case "e": return got.kind === "fault" && got.label === FAULTS[want.v as number];
    // The reader drops spaces around stored text.
    default: return got.kind === "text" ? got.t.trim() === String(want.v ?? "").trim() : got.kind === "empty" && !want.v;
  }
}

function checkFile(engine: Engine, path: string, name: string, tally: Tally): void {
  let book: XLSX.WorkBook;
  try {
    book = XLSX.read(readFileSync(path), { cellFormula: true, cellHTML: false, cellText: false });
  } catch {
    return;
  }
  if (book.Props?.Application !== "Microsoft Excel") return;
  tally.files++;
  const tabs = book.SheetNames;
  const ends = tabs.map((t) => XLSX.utils.decode_range(book.Sheets[t]["!ref"] ?? "A1").e);
  tabs.forEach((tabName, tab) => {
    const sheet = book.Sheets[tabName];
    for (const [at, cell] of Object.entries(sheet) as [string, XLSX.CellObject][]) {
      if (at[0] === "!" || !cell.f || (cell.F && cell.F !== at) || cell.v === undefined || VOLATILE.test(cell.f)) continue;
      const here = XLSX.utils.decode_cell(at);
      // The same formula copied down a column is one shape.
      const shape = `${name}|${tab}|${cell.f.replace(/(\$?)([A-Z]{1,3})(\$?)(\d+)/g, (_, a, c, b, r) =>
        `${a ? c : `C${XLSX.utils.decode_col(c) - here.c}`}${b ? r : `R${Number(r) - 1 - here.r}`}`)}`;
      if (shape in tally.shapes && tally.formulas > 400_000) continue;
      const cells = new Map<Pos, string>();
      let why = here.c < 1024 && here.r < 65536 ? "" : "too far out";
      const wanted = areas(cell.f, tab, tabs);
      const readsItself = wanted?.some(([on, r1, c1, r2, c2]) =>
        on === tab && r1 <= here.r && here.r <= r2 && c1 <= here.c && here.c <= c2);
      if (readsItself) continue;
      tally.formulas++;
      if (!wanted) why = "another workbook";
      for (const [on, r1, c1, r2, c2] of wanted ?? []) {
        const [bottom, right] = [Math.min(r2, ends[on].r), Math.min(c2, ends[on].c)];
        if ((bottom - r1 + 1) * (right - c1 + 1) > LARGEST_RANGE) why = "range is too large";
        else
          for (let r = r1; r <= bottom; r++)
            for (let c = c1; c <= right; c++) {
              const read = book.Sheets[tabs[on]][XLSX.utils.encode_cell({ r, c })];
              const text = read ? asText(read) : "";
              if (text && c < 1024 && r < 65536) cells.set(pos(on, r, c), text);
            }
      }
      if (cells.size > 999) why = "range is too large";
      let right = false;
      if (!why) {
        // On its own tab, so bare references work, and in its own place, for ROW().
        const home = pos(tab, here.r, here.c);
        cells.set(home, `=${cell.f}`);
        const built = engine.build(cells, tabs);
        if (!built.ok) why = built.why;
        else {
          tally.understood++;
          const got = engine.run(built.program, new Map(), 0).get(home);
          right = agrees(got, cell);
          if (right) tally.same++;
          else if (got?.kind === "number" && cell.t === "n") tally.otherNumber++;
          if (!right && tally.wrong.length < 400 && (tally.shapes[shape]?.[1] ?? true))
            tally.wrong.push(`${name}!${tabName}!${at} =${cell.f} | Excel ${cell.t}:${String(cell.v)} | here ${JSON.stringify(got, (_, v) => (typeof v === "bigint" ? Number(v) / 1e18 : v))}`);
        }
      }
      if (why && !(shape in tally.shapes)) tally.refused[why] = (tally.refused[why] ?? 0) + 1;
      const before = tally.shapes[shape];
      tally.shapes[shape] = [!why, !why && right && (before?.[1] ?? true)];
    }
  });
}

const [folder, workers = "4", shard] = process.argv.slice(2);
if (shard !== undefined) {
  const engine = await Engine.load(readFileSync(new URL("../public/engine.wasm", import.meta.url)));
  const tally: Tally = { files: 0, formulas: 0, understood: 0, same: 0, otherNumber: 0, shapes: {}, refused: {}, wrong: [] };
  const all = (readdirSync(folder, { recursive: true }) as string[]).filter((f) => f.endsWith(".xlsx") && !f.includes("~$")).sort();
  all.forEach((f, i) => i % Number(workers) === Number(shard) && checkFile(engine, join(folder, f), relative(folder, join(folder, f)), tally));
  process.stdout.write(JSON.stringify(tally));
} else {
  const parts = await Promise.all(
    Array.from({ length: Number(workers) }, (_, i) => new Promise<Tally>((resolve, reject) => {
      const child = spawn(process.execPath, ["--disable-warning=ExperimentalWarning", import.meta.filename, folder, workers, String(i)], { stdio: ["ignore", "pipe", "inherit"] });
      let out = "";
      child.stdout.on("data", (d) => (out += d));
      child.on("close", (code) => (code ? reject(new Error(`worker ${i} failed`)) : resolve(JSON.parse(out))));
    })),
  );
  const sum = (pick: (t: Tally) => number) => parts.reduce((n, t) => n + pick(t), 0);
  const shapes = parts.flatMap((t) => Object.values(t.shapes));
  const refused: Record<string, number> = {};
  for (const t of parts) for (const [why, n] of Object.entries(t.refused)) refused[why] = (refused[why] ?? 0) + n;
  const summary = {
    files: sum((t) => t.files),
    cells: { formulas: sum((t) => t.formulas), understood: sum((t) => t.understood), same: sum((t) => t.same), otherNumber: sum((t) => t.otherNumber) },
    distinct: { formulas: shapes.length, understood: shapes.filter((s) => s[0]).length, same: shapes.filter((s) => s[1]).length },
    refused: Object.fromEntries(Object.entries(refused).sort((a, b) => b[1] - a[1]).slice(0, 40)),
  };
  console.log(JSON.stringify(summary, null, 2));
  writeFileSync(process.env.WRONG ?? "/dev/null", parts.flatMap((t) => t.wrong).join("\n"));
}
