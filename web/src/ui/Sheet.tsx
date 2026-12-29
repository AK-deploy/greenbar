/** The spreadsheet, on green-bar paper. */
import { useMemo } from "preact/hooks";
import { isFormula, isNumber } from "../book.ts";
import { colName, pos, split, type Pos } from "../cells.ts";
import { toDollars } from "../deal.ts";
import { money as dollars, show } from "../format.ts";
import { book, built, changed, deal, engine, focusPerson, live, paid, payments, selected, tab, values } from "../state.ts";
import { trail } from "../trace.ts";

const LEAST_ROWS = 18;
const LEAST_COLS = 8;

export function Sheet() {
  const { cells, moneyIn, payouts, tabs } = book.value;
  const [rows, cols] = useMemo(() => {
    let [r, c] = [LEAST_ROWS, LEAST_COLS];
    for (const at of cells.keys()) {
      const s = split(at);
      if (s.tab === tab.value) [r, c] = [Math.max(r, s.row + 2), Math.max(c, s.col + 2)];
    }
    return [r, c];
  }, [cells, tab.value]);

  const payees = new Map(payouts.map((p) => [p.cell, p.to]));
  const steps = useMemo(() => {
    const b = built.value;
    return selected.value !== null && b?.ok ? trail(engine.value!, b.program, book.value, selected.value) : null;
  }, [selected.value, built.value, book.value]);
  const numeric = useMemo(() => {
    // Columns that hold more numbers than words, so headings can sit over them.
    const tally = new Map<number, number>();
    for (const [at, text] of cells) {
      const s = split(at);
      if (s.tab === tab.value) tally.set(s.col, (tally.get(s.col) ?? 0) + (isFormula(text) || isNumber(text) ? 1 : -1));
    }
    return new Set([...tally].filter(([, n]) => n > 0).map(([col]) => col));
  }, [cells, tab.value]);
  const most = Math.max(1, ...(deal.value?.shares.map((s) => s.at(-1)!) ?? []));

  return (
    <div class="sheet">
      <table role="grid" aria-label="Spreadsheet">
        <thead>
          <tr><th />{Array.from({ length: cols }, (_, c) => <th key={c}>{colName(c)}</th>)}<th class="rest" /></tr>
        </thead>
        <tbody>
          {Array.from({ length: rows }, (_, r) => {
            const line = Array.from({ length: cols }, (_, c) => pos(tab.value, r, c));
            const payout = line.find((at) => payees.has(at));
            const person = payout === undefined ? null : payees.get(payout)!;
            const punched = person && live.value ? ((paid.value.get(person) ?? 0) > 0 ? "paid" : "waiting") : "";
            const words = line.filter((at) => cells.has(at));
            const allText = words.length > 0 && words.every((at) => !isFormula(cells.get(at)) && !isNumber(cells.get(at)));
            const look = [
              Math.floor(r / 3) % 2 ? "" : "bar",
              person && focusPerson.value === person ? "focus" : "",
              allText && words.length > 1 ? "heads" : allText && r === 0 ? "title" : "",
            ];
            return (
              <tr
                key={r}
                class={look.filter(Boolean).join(" ")}
                onPointerEnter={() => (focusPerson.value = person)}
                onPointerLeave={() => (focusPerson.value = null)}
              >
                <th class={punched}>{r + 1}</th>
                {line.map((at) => <Cell key={at} at={at} payee={payees.get(at)} money={at === moneyIn} step={steps?.get(at)} most={most} over={numeric.has(split(at).col)} />)}
                <td class="rest" />
              </tr>
            );
          })}
        </tbody>
      </table>
      {tabs.length > 1 && (
        <nav class="tabs">
          {tabs.map((name, i) => <button key={name} class={i === tab.value ? "on" : ""} onClick={() => (tab.value = i)}>{name}</button>)}
        </nav>
      )}
    </div>
  );
}

interface CellProps {
  at: Pos;
  payee?: string;
  money: boolean;
  /** How many formulas stand between this cell and the picked one. */
  step?: number;
  /** The most any person can get, for the length of the bars. */
  most: number;
  /** The column is mostly numbers. */
  over: boolean;
}

/** What the last payment sent someone. */
function Sent({ to }: { to: string }) {
  const [last] = payments.value;
  const got = last?.sent.get(to);
  return got && last.book === book.value ? <ins key={last.hash}>+{dollars(got)}</ins> : null;
}

function Cell({ at, payee, money, step, most, over }: CellProps) {
  const text = book.value.cells.get(at) ?? "";
  const value = values.value.get(at);
  const shown = show(value, text, !!payee);
  const kind = value?.kind === "text" ? "text" : value?.kind === "fault" ? "fault" : "number";
  const first = book.value.payouts.find((p) => p.to === payee)?.cell === at;
  const typedIn = isNumber(text) && !money;
  const names = [
    kind,
    isFormula(text) ? "formula" : typedIn ? "typed" : "",
    money ? "money" : "",
    payee ? "pays" : "",
    over ? "over" : "",
    book.value.editors.has(at) ? "open" : "",
    changed.value && live.value!.book.cells.get(at) !== book.value.cells.get(at) ? "new" : "",
    selected.value === at ? "selected" : step ? `step s${Math.min(step, 4)}` : "",
  ];
  const full = payee && value?.kind === "number" ? Math.max(0, Math.min(1, toDollars(value.n) / most)) : 0;
  return (
    <td class={names.filter(Boolean).join(" ")} onClick={() => (selected.value = at)}>
      {payee && <i class="fill" style={{ transform: `scaleX(${full})` }} />}
      {payee && first && <Sent to={payee} />}
      <span>{shown}</span>
    </td>
  );
}
