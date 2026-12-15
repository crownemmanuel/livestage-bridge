import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { App } from "./App";
import { Output } from "./Output";
import "./styles.css";

// One page for both windows: the projector window ("output") shows only the picture.
const isOutput = (() => {
  try {
    return getCurrentWindow().label === "output";
  } catch {
    return location.hash === "#/output";
  }
})();
document.documentElement.classList.toggle("is-output", isOutput);

createRoot(document.getElementById("root")!).render(<StrictMode>{isOutput ? <Output /> : <App />}</StrictMode>);
