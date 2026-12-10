// SPDX-License-Identifier: GPL-3.0-or-later
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./estilos.css";
import { iniciarTema } from "./tema";
import { aplicarConfigLocal } from "./ia/provedor";

iniciarTema();
aplicarConfigLocal();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
