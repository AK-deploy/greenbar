import "@fontsource-variable/chivo";
import "@fontsource-variable/chivo-mono";
import { render } from "preact";
import "./style.css";
import { App } from "./ui/App.tsx";
import { start } from "./start.ts";

render(<App />, document.getElementById("app")!);
start();
