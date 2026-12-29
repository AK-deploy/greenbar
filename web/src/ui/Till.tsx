/** The big number, the one button, and whether the deal holds. */
import type { Trouble } from "../deal.ts";
import { EXPLORER, money, shortAddress } from "../format.ts";
import {
  amount, askEveryone, book, built, busy, changed, deal, likeExcel, live, more, pay, problem, publish, received, setAmount, sound,
  undo, votes,
} from "../state.ts";
import { saveFile } from "../start.ts";
import { toA1 } from "../cells.ts";
import { Icon } from "./icons.tsx";

export function Till() {
  const sheet = live.value;
  return (
    <section class="till">
      <p class="what">The spreadsheet that pays people</p>
      <label>
        <span>Money in</span>
        <input
          class="amount"
          inputMode="decimal"
          value={money(amount.value)}
          style={{ "--letters": Math.max(10, money(amount.value).length) }}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => {
            setAmount(Number(e.currentTarget.value.replace(/[^\d.]/g, "")));
            e.currentTarget.value = money(amount.value);
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      </label>
      <Main />
      {problem.value ? <p class="bad"><Icon name="cross" size={16} />{problem.value}</p> : <Verdict />}
      {likeExcel.value && <LikeExcel {...likeExcel.value} />}
      <p class="where">
        {sheet && (
          <>
            <a href={`${EXPLORER}/contract/${sheet.address}`} target="_blank" rel="noreferrer">
              <Icon name="link" size={16} />{shortAddress(sheet.address)}
            </a>
            <button class="quiet" aria-label="Copy link" onClick={() => navigator.clipboard.writeText(location.href)}>
              <Icon name="copy" size={16} />
            </button>
          </>
        )}
        <button class="quiet" onClick={() => void saveFile()}><Icon name="save" size={16} />Excel</button>
      </p>
    </section>
  );
}

/** The one thing to do next. */
function Main() {
  if (busy.value) return <button class="main" disabled><Dots label={busy.value} /></button>;
  if (!live.value) return <button class="main" disabled={!sound.value} onClick={publish}>Publish on Stellar</button>;
  if (changed.value) {
    const { yes, all, mine } = votes.value!;
    return (
      <div class="ask">
        <button class="main" disabled={!mine || !sound.value} onClick={askEveryone}>
          {yes ? "Agree" : `Ask all ${all}`}
        </button>
        {yes ? <span>{yes} of {all}</span> : <button class="quiet" onClick={undo}><Icon name="back" />Undo</button>}
      </div>
    );
  }
  const due = amount.value - received.value;
  if (due > 0) return <button class="main" onClick={pay}>Pay {money(due)}</button>;
  return <button class="main again" onClick={() => setAmount(received.value + more.value)}>Add {money(more.value)}</button>;
}

function LikeExcel({ same, formulas, frozen }: { same: number; formulas: number; frozen: number }) {
  const all = formulas + frozen;
  if (!all) return null;
  return (
    <p class={same === all ? "good" : "bad"}>
      <Icon name={same === all ? "check" : "cross"} size={16} />{same} of {all} same as Excel
    </p>
  );
}

export function Dots({ label }: { label?: string | null }) {
  return <span class="busy">{label}<i /><i /><i /></span>;
}

function Verdict() {
  const b = built.value;
  if (b && !b.ok) return <p class="bad"><Icon name="cross" size={16} />{toA1(b.at)}: {b.why}</p>;
  if (!book.value.payouts.length) return <p class="bad"><Icon name="person" size={16} />Pick who gets paid</p>;
  const shape = deal.value;
  if (!shape) return null;
  const [worst] = shape.troubles;
  if (worst) {
    return (
      <button class="bad" onClick={() => setAmount(worst.at)}>
        <Icon name="cross" size={16} />{words(worst)}
      </button>
    );
  }
  return <p class="good"><Icon name="check" size={16} />Adds up at {shape.tried.toLocaleString("en-US")} amounts</p>;
}

function words(t: Trouble): string {
  // Trials sit a cent either side of a deal's own numbers.
  const at = `past ${money(Math.floor(t.at))}`;
  switch (t.kind) {
    case "too-much": return `Pays ${money(t.by!)} too much ${at}`;
    case "falls": return `${t.who} loses ${money(t.by!)} ${at}`;
    case "fault": return `${t.who} breaks ${at}`;
  }
}
