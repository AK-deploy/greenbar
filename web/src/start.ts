/** Loads the engine, then whatever the address bar or a dropped file asks for. */
import { StrKey } from "@stellar/stellar-sdk";
import { Engine } from "./engine.ts";
import { engine, live, openAddress, openCells, openSample, problem } from "./state.ts";

export async function start(): Promise<void> {
  const bytes = await (await fetch("/engine.wasm")).arrayBuffer();
  engine.value = await Engine.load(bytes);
  follow();
  addEventListener("popstate", follow);
  addEventListener("dragover", (e) => e.preventDefault());
  addEventListener("drop", (e) => {
    e.preventDefault();
    const file = e.dataTransfer?.files[0];
    if (file) void openFile(file);
  });
}

function follow(): void {
  const address = location.hash.slice(1);
  if (address === (live.value?.address ?? "")) return;
  if (StrKey.isValidContract(address)) void openAddress(address);
  else openSample("film");
}

export async function openFile(file: File): Promise<void> {
  try {
    const { readWorkbook } = await import("./xlsx.ts");
    const { cells, tabs } = readWorkbook(engine.value!, await file.arrayBuffer());
    openCells(cells, tabs);
  } catch (error) {
    problem.value = error instanceof Error ? error.message : "That file did not open";
  }
}
