/** The formula line: what is in the picked cell, and what it is for. */
import { useEffect, useRef } from "preact/hooks";
import { StrKey } from "@stellar/stellar-sdk";
import { isFormula, isNumber } from "../book.ts";
import { split, toA1, pos } from "../cells.ts";
import { addresses, book, busy, edit, live, markMoney, selected, setAddress, toggleEditor, togglePayout, values } from "../state.ts";
import { shortAddress } from "../format.ts";
import { filledIn } from "../trace.ts";
import { Icon } from "./icons.tsx";

export function Line() {
  const at = selected.value;
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement;
      if (typing || selected.value === null || e.metaKey || e.ctrlKey || e.altKey) return;
      const move = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }[e.key];
      const { tab, row, col } = split(selected.value);
      if (move) {
        selected.value = pos(tab, Math.max(0, row + move[0]), Math.max(0, col + move[1]));
        e.preventDefault();
      } else if (e.key === "Escape") selected.value = null;
      else if (e.key === "Delete" || e.key === "Backspace") edit(selected.value, "");
      else if (e.key.length === 1 || e.key === "Enter" || e.key === "F2") {
        input.current?.focus();
        if (e.key.length === 1) input.current?.select();
        else e.preventDefault();
      }
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);

  if (at === null) return <div class="line" />;
  const text = book.value.cells.get(at) ?? "";
  const payout = book.value.payouts.find((p) => p.cell === at);
  const isMoney = book.value.moneyIn === at;
  const mine = book.value.editors.has(at);
  const address = payout && addresses.value.get(payout.to);

  const commit = (value: string) => value !== text && edit(at, value);
  return (
    <div class="line">
      <b>{toA1(at)}</b>
      <input
        ref={input}
        key={at}
        aria-label={`Cell ${toA1(at)}`}
        value={isMoney ? "" : text}
        placeholder={isMoney ? "All the money received" : ""}
        disabled={!!busy.value || isMoney}
        spellcheck={false}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit(e.currentTarget.value), e.currentTarget.blur();
          if (e.key === "Escape") (e.currentTarget.value = text), e.currentTarget.blur();
        }}
        onBlur={(e) => commit(e.currentTarget.value)}
      />
      {isFormula(text) && <output>{filledIn(text, at, book.value, values.value)}</output>}
      {isNumber(text) && !isMoney && !live.value && (
        <>
          <button class="chip" onClick={() => markMoney(at)}><Icon name="money" size={16} />Money in</button>
          <button class={`chip ${mine ? "on" : ""}`} aria-pressed={mine} onClick={() => toggleEditor(at)}>
            <Icon name="pen" size={16} />Can change
          </button>
        </>
      )}
      {live.value && mine && <span class="chip"><Icon name="pen" size={16} />Can change</span>}
      {!isMoney && !live.value && (isFormula(text) || payout) && (
        <button class={`chip ${payout ? "on" : ""}`} aria-pressed={!!payout} onClick={() => togglePayout(at)}>
          <Icon name="person" size={16} />{payout ? payout.to : "Pay this"}
        </button>
      )}
      {payout && (live.value && address ? (
        <a class="chip" href={`https://stellar.expert/explorer/testnet/account/${address}`} target="_blank" rel="noreferrer">
          <Icon name="link" size={16} />{shortAddress(address)}
        </a>
      ) : (
        <input
          class="address"
          key={payout.to}
          aria-label={`Address of ${payout.to}`}
          placeholder="Test account"
          value={address ?? ""}
          onChange={(e) => {
            const typed = e.currentTarget.value.trim();
            const ok = typed === "" || StrKey.isValidEd25519PublicKey(typed) || StrKey.isValidContract(typed);
            e.currentTarget.setCustomValidity(ok ? "" : "Not a Stellar address");
            if (ok) setAddress(payout.to, typed);
          }}
        />
      ))}
    </div>
  );
}
