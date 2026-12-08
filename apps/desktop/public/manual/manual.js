// SPDX-License-Identifier: GPL-3.0-or-later
// Procura no manual e abre os links externos no navegador do sistema.
(function () {
  const semAcento = (s) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
  const campo = document.getElementById("procurar");
  const secoes = Array.from(document.querySelectorAll("main section"));
  const itens = Array.from(document.querySelectorAll("#lista-sumario li"));

  campo.addEventListener("input", () => {
    const termo = semAcento(campo.value.trim());
    secoes.forEach((s, i) => {
      const combina = !termo || semAcento(s.textContent).includes(termo);
      s.hidden = !combina;
      const item = itens.find((li) => li.querySelector("a").getAttribute("href") === `#${s.id}`);
      if (item) item.hidden = !combina;
    });
  });

  // Marca no sumário a seção que está na tela.
  const observador = new IntersectionObserver(
    (entradas) => {
      for (const e of entradas) {
        if (!e.isIntersecting) continue;
        itens.forEach((li) => li.classList.toggle("atual", li.querySelector("a").getAttribute("href") === `#${e.target.id}`));
      }
    },
    { rootMargin: "0px 0px -70% 0px" },
  );
  secoes.forEach((s) => observador.observe(s));

  // Links externos (site, e-mail) abrem fora da janela do manual.
  document.addEventListener("click", (ev) => {
    const a = ev.target.closest("a[href]");
    if (!a) return;
    const url = a.getAttribute("href");
    if (!/^(https?:|mailto:)/.test(url)) return;
    ev.preventDefault();
    const tauri = window.__TAURI_INTERNALS__;
    if (tauri) tauri.invoke("plugin:opener|open_url", { url });
    else window.open(url, "_blank", "noopener");
  });

  // Imagens ampliadas ao clicar.
  document.addEventListener("click", (ev) => {
    const img = ev.target.closest("figure img");
    if (img) document.body.classList.toggle("ampliada", img.classList.toggle("zoom"));
    else if (document.body.classList.contains("ampliada")) {
      document.querySelector("img.zoom")?.classList.remove("zoom");
      document.body.classList.remove("ampliada");
    }
  });
})();
