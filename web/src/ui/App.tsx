import { useRef } from "preact/hooks";
import { busy, openSample, ready, sampleId } from "../state.ts";
import { samples } from "../samples.ts";
import { openFile } from "../start.ts";
import { Icon } from "./icons.tsx";
import { Line } from "./Line.tsx";
import { News } from "./News.tsx";
import { Sheet } from "./Sheet.tsx";
import { Stripes } from "./Stripes.tsx";
import { Dots, Till } from "./Till.tsx";
import { Wallet } from "./Wallet.tsx";

export function App() {
  const file = useRef<HTMLInputElement>(null);
  return (
    <div class="paper">
      <header>
        <h1><img src="/icon.svg" alt="" width="28" height="28" />Greenbar</h1>
        <nav aria-label="Sheets">
          {samples.map((s) => (
            <button key={s.id} disabled={!!busy.value} class={sampleId.value === s.id ? "on" : ""} onClick={() => openSample(s.id)}>
              {s.name}
            </button>
          ))}
          <button disabled={!!busy.value} onClick={() => file.current!.click()}><Icon name="open" size={18} />Yours</button>
          <input
            ref={file}
            type="file"
            hidden
            accept=".xlsx,.xlsm,.xls,.csv,.ods"
            onChange={(e) => {
              const [picked] = e.currentTarget.files ?? [];
              if (picked) void openFile(picked);
              e.currentTarget.value = "";
            }}
          />
        </nav>
        <Wallet />
      </header>
      {ready.value ? (
        <main>
          <Till />
          <News />
          <Stripes />
          <Line />
          <Sheet />
        </main>
      ) : (
        <main class="opening" aria-busy="true"><Dots /></main>
      )}
    </div>
  );
}
