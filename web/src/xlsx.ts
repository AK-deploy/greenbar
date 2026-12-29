/** Reads somebody's own .xlsx or .csv into cells the engine understands. */
import * as XLSX from "xlsx";
import { isFormula } from "./book.ts";
import { pos, split, type Pos } from "./cells.ts";
import type { Engine } from "./engine.ts";

export interface Workbook {
  cells: Map<Pos, string>;
  tabs: string[];
  /** Formulas the engine does not know, kept as plain notes with Excel's last answer. */
  frozen: Pos[];
}

const MOST_CELLS = 1000;

export function readWorkbook(engine: Engine, bytes: ArrayBuffer): Workbook {
  const book = XLSX.read(bytes, { cellFormula: true, cellNF: true, cellHTML: false });
  const names = definedNames(book);
  const cells = new Map<Pos, string>();
  const answers = new Map<Pos, string>();
  book.SheetNames.forEach((name, tab) => {
    for (const [at, cell] of Object.entries(book.Sheets[name]) as [string, XLSX.CellObject][]) {
      if (at.startsWith("!") || (cell.v === undefined && !cell.f)) continue;
      const { r, c } = XLSX.utils.decode_cell(at);
      if (r >= 65_536 || c >= 1024) continue;
      const here = pos(tab, r, c);
      const plain = typed(cell);
      if (cell.f) answers.set(here, plain);
      cells.set(here, cell.f ? `=${withoutNames(cell.f, names)}` : plain);
    }
  });
  if (!cells.size) throw new Error("That sheet is empty");
  if (cells.size > MOST_CELLS) throw new Error(`Too big: ${cells.size.toLocaleString("en-US")} cells, the most is 1,000`);

  // Swap out what the engine cannot run, one cell at a time, until it builds.
  const frozen: Pos[] = [];
  for (;;) {
    const result = engine.build(cells, book.SheetNames);
    if (result.ok) return { cells, tabs: book.SheetNames, frozen };
    if (!isFormula(cells.get(result.at))) throw new Error(`${cellName(result.at)}: ${result.why}`);
    cells.set(result.at, answers.get(result.at) || "'");
    frozen.push(result.at);
  }
}

function cellName(at: Pos): string {
  const { row, col } = split(at);
  return XLSX.utils.encode_cell({ r: row, c: col });
}

/** What someone would type to get this value. */
function typed(cell: XLSX.CellObject): string {
  if (cell.t === "n") {
    const format = String(cell.z ?? "");
    const n = cell.v as number;
    if (/%/.test(format)) return `${Number((n * 100).toPrecision(15))}%`;
    if (XLSX.SSF.is_date(format) && n >= 61) {
      const d = XLSX.SSF.parse_date_code(n);
      if (d && !d.H && !d.M && !d.S) return `${d.y}-${String(d.m).padStart(2, "0")}-${String(d.d).padStart(2, "0")}`;
    }
    return String(n);
  }
  if (cell.t === "b") return cell.v ? "TRUE" : "FALSE";
  if (cell.t === "e" || cell.v === undefined) return "'";
  const text = String(cell.v);
  // Words that look like something else need the quote mark Excel uses.
  return /^[='\d.+-]|^(true|false)$/i.test(text) ? `'${text}` : text;
}

/** Names such as `Fee_rate` that stand for a single place. */
function definedNames(book: XLSX.WorkBook): Map<string, string> {
  const names = new Map<string, string>();
  for (const { Name, Ref, Sheet } of book.Workbook?.Names ?? []) {
    if (Sheet === undefined && !Name.startsWith("_") && /^('[^']+'|[\w.]+)!\$?[A-Z]+\$?\d+(:\$?[A-Z]+\$?\d+)?$/.test(Ref)) {
      names.set(Name.toLowerCase(), Ref);
    }
  }
  return names;
}

function withoutNames(formula: string, names: Map<string, string>): string {
  if (!names.size) return formula;
  return formula
    .split(/("(?:[^"]|"")*"|'(?:[^']|'')*')/)
    .map((part, i) => (i % 2 ? part : part.replace(/[A-Za-z_][\w.]*(?![\w.(!])/g, (word) => names.get(word.toLowerCase()) ?? word)))
    .join("");
}
