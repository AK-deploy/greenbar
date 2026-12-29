/** Loads the engine, then whatever the address bar or a dropped file asks for. */
import { StrKey } from "@stellar/stellar-sdk";
import { signer } from "./wallet.ts";
import { Engine } from "./engine.ts";
import { book, engine, live, openAddress, openSample, openWorkbook, problem, ready, values } from "./state.ts";

export async function start(): Promise<void> {
  const bytes = await (await fetch("/engine.wasm")).arrayBuffer();
  engine.value = await Engine.load(bytes);
  await follow();
  ready.value = true;
  addEventListener("popstate", () => void follow());
  // Opening an account takes a few seconds, so start as soon as someone touches the page.
  addEventListener("pointerdown", () => void signer().catch(() => {}), { once: true });
  addEventListener("dragover", (e) => e.preventDefault());
  addEventListener("drop", (e) => {
    e.preventDefault();
    const file = e.dataTransfer?.files[0];
    if (file) void openFile(file);
  });
}

async function follow(): Promise<void> {
  const address = location.hash.slice(1);
  if (address === (live.value?.address ?? "")) return;
  if (StrKey.isValidContract(address)) await openAddress(address);
  else openSample("film");
}

export async function openFile(file: File): Promise<void> {
  try {
    const { readWorkbook } = await import("./xlsx.ts");
    openWorkbook(readWorkbook(engine.value!, await file.arrayBuffer()));
  } catch (error) {
    problem.value = error instanceof Error ? error.message : "That file did not open";
  }
}

/** Hands the sheet back as an Excel file. */
export async function saveFile(): Promise<void> {
  const { writeWorkbook } = await import("./xlsx.ts");
  const bytes = writeWorkbook(book.value.cells, book.value.tabs, values.value);
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes as BlobPart]));
  link.download = `${live.value?.address.slice(0, 8) ?? "greenbar"}.xlsx`;
  link.click();
  URL.revokeObjectURL(link.href);
}
