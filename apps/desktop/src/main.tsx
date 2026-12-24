import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@export2/ui/tokens.css";
import "@export2/ui/components.css";
import "./styles.css";
import { App } from "./App";

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
