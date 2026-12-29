/** Reads somebody's own .xlsx or .csv into cells the engine understands. */
import * as XLSX from "xlsx";
import { isFormula } from "./book.ts";
import { pos, split, type Pos } from "./cells.ts";
import { plain, type Engine, type Value } from "./engine.ts";

export interface Workbook {
  cells: Map<Pos, string>;
  tabs: string[];
  /** Formulas the engine does not know, kept as Excel's last answer. */
  frozen: Pos[];
  /** How many of the other formulas give the answer Excel saved. */
  same: number;
  formulas: number;
}

const MOST_CELLS = 1000;

export function readWorkbook(engine: Engine, bytes: ArrayBuffer): Workbook {
  const book = XLSX.read(bytes, { cellFormula: true, cellNF: true, cellHTML: false, sheetStubs: true });
  const names = definedNames(book);
  const cells = new Map<Pos, string>();
  const saved = new Map<Pos, XLSX.CellObject>();
  book.SheetNames.forEach((name, tab) => {
    for (const [at, cell] of Object.entries(book.Sheets[name]) as [string, XLSX.CellObject][]) {
      // A stub is a cell with no saved answer, as files written by a script have.
      const answered = cell.t !== "z" && cell.v !== undefined;
      if (at.startsWith("!") || (!answered && !cell.f)) continue;
      const { r, c } = XLSX.utils.decode_cell(at);
      if (r >= 65_536 || c >= 1024) continue;
      const here = pos(tab, r, c);
      if (cell.f && answered) saved.set(here, cell);
      cells.set(here, cell.f ? `=${withoutNames(cell.f, names)}` : typed(cell));
    }
  });
  if (!cells.size) throw new Error("That sheet is empty");
  if (cells.size > MOST_CELLS) throw new Error(`Too big: ${cells.size.toLocaleString("en-US")} cells, the most is 1,000`);

  // Swap out what the engine cannot run, one cell at a time, until it builds.
  const frozen: Pos[] = [];
  for (;;) {
    const result = engine.build(cells, book.SheetNames);
    if (result.ok) {
      const values = engine.run(result.program, new Map(), Date.now() / 1000);
      const checked = [...saved].filter(([at]) => isFormula(cells.get(at)));
      const same = checked.filter(([at, cell]) => agrees(values.get(at), cell)).length;
      return { cells, tabs: book.SheetNames, frozen, same, formulas: checked.length };
    }
    if (!isFormula(cells.get(result.at))) throw new Error(`${cellName(result.at)}: ${result.why}`);
    const last = saved.get(result.at);
    cells.set(result.at, last ? typed(last) : "'");
    frozen.push(result.at);
  }
}

/** Whether a value is the one Excel stored. */
export function agrees(got: Value | undefined, want: XLSX.CellObject): boolean {
  switch (want.t) {
    case "n": {
      if (got?.kind !== "number") return false;
      const [a, b] = [Number(plain(got.n)), want.v as number];
      return Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));
    }
    case "b":
      return got?.kind === "logical" && got.b === want.v;
    case "e":
      return got?.kind === "fault" && got.label === ERRORS[want.v as number];
    default: {
      // The reader drops spaces around stored text.
      const text = String(want.v ?? "").trim();
      return got?.kind === "text" ? got.t.trim() === text : text === "" && (!got || got.kind === "empty");
    }
  }
}

/** Excel's numbers for the errors it stores. */
export const ERRORS: Record<number, string> = {
  0x07: "#DIV/0!", 0x0f: "#VALUE!", 0x17: "#REF!", 0x1d: "#NAME?", 0x24: "#NUM!", 0x2a: "#N/A",
};

/** Turns the sheet back into a file Excel opens, formulas and all. */
export function writeWorkbook(cells: Map<Pos, string>, tabs: string[], values: Map<Pos, Value>): Uint8Array {
  const book = XLSX.utils.book_new();
  tabs.forEach((name, tab) => {
    const sheet: XLSX.WorkSheet = {};
    const end = { r: 0, c: 0 };
    for (const [at, text] of cells) {
      const place = split(at);
      if (place.tab !== tab) continue;
      const [r, c] = [place.row, place.col];
      [end.r, end.c] = [Math.max(end.r, r), Math.max(end.c, c)];
      const cell = stored(values.get(at));
      if (isFormula(text)) cell.f = text.slice(1);
      if (/^[^=].*%$/.test(text)) cell.z = "0.##%";
      if (/^\d{4}-\d\d-\d\d$/.test(text)) cell.z = "yyyy-mm-dd";
      sheet[XLSX.utils.encode_cell({ r, c })] = cell;
    }
    sheet["!ref"] = XLSX.utils.encode_range({ s: { r: 0, c: 0 }, e: end });
    XLSX.utils.book_append_sheet(book, sheet, name);
  });
  return new Uint8Array(XLSX.write(book, { type: "array", bookType: "xlsx" }));
}

function stored(value: Value | undefined): XLSX.CellObject {
  switch (value?.kind) {
    case "number":
      return { t: "n", v: Number(plain(value.n)) };
    case "logical":
      return { t: "b", v: value.b };
    case "text":
      return { t: "s", v: value.t };
    case "fault":
      return { t: "e", v: Number(Object.keys(ERRORS).find((code) => ERRORS[Number(code)] === value.label)) };
    default:
      return { t: "s", v: "" };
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
