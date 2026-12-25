import "@fontsource-variable/inter/wght.css";
import "@fontsource-variable/jetbrains-mono/wght.css";
import "./app/styles.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { loadLanguage } from "./app/language";

const root = document.getElementById("root");
if (!root) throw new Error("#root bulunamadı");
// Yanlış dil bir an görünmesin diye dil öğrenilmeden çizilmez.
void loadLanguage().then(() =>
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
);
