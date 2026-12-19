// Se inyecta en TikTok: atajos de teclado, colores estilo Spotifast y pausa al minimizar.
(() => {
  if (window.top !== window || window.__tikrust) return;
  window.__tikrust = true;

  // --- Atajos: avisan a Rust por IPC ---
  const comandos = { F11: "fullscreen", F9: "ontop" };
  window.addEventListener(
    "keydown",
    (e) => {
      const cmd = comandos[e.key];
      if (cmd) {
        e.preventDefault();
        e.stopPropagation();
        window.ipc.postMessage(cmd);
      } else if (e.key === "Escape") {
        // No se bloquea: TikTok también usa Esc para cerrar ventanas.
        window.ipc.postMessage("escape");
      }
    },
    true
  );

  // --- Colores estilo Spotifast ---
  // TikTok define su rosa en variables CSS (--tux-colorPrimary, --ui-shape-primary...).
  // Se buscan una vez y se reemplazan por el verde, respetando la transparencia.
  const VERDE_HEX = "#1ed760";
  const VERDE_RGB = "30, 215, 96";
  const ROSA_HEX = /#(fe2c55|ff3b5c|f1204a|ea284e)/gi;
  const ROSA_RGB = /(254|255),\s*(44|59),\s*(85|92)/g;

  const FIJO = `
    [class*="--IDot"], [class*="StyledNavBadgeDot"], [class*="DivProgressBarElapsed"] {
      background-color: ${VERDE_HEX} !important;
    }
    /* Botones verdes con texto negro, como en Spotify */
    [data-testid="tux-web-button-container"][style*="ui-shape-primary)"] { color: #000 !important; }
    input, textarea { caret-color: ${VERDE_HEX} !important; }
    ::-webkit-scrollbar { width: 8px; height: 8px; }
    ::-webkit-scrollbar-track { background: transparent; }
    ::-webkit-scrollbar-thumb { background: #3e3e3e; border-radius: 8px; }
    ::-webkit-scrollbar-thumb:hover { background: #5a5a5a; }
    ::selection { background: ${VERDE_HEX}; color: #000; }
  `;

  const tema = document.createElement("style");
  tema.id = "tikrust-tema";
  const cambios = new Map(); // variable -> valor verde (se acumula: no se pierde al re-pintar)

  const pintar = () => {
    const cs = getComputedStyle(document.documentElement);
    let nuevos = false;
    for (let i = 0; i < cs.length; i++) {
      const p = cs[i];
      if (!p.startsWith("--") || cambios.has(p)) continue;
      const v = cs.getPropertyValue(p);
      const verde = v.replace(ROSA_HEX, VERDE_HEX).replace(ROSA_RGB, VERDE_RGB);
      if (verde !== v) {
        cambios.set(p, verde.trim());
        nuevos = true;
      }
    }
    if (nuevos || !tema.textContent) {
      let vars = "";
      for (const [p, v] of cambios) vars += `${p}: ${v} !important;`;
      // TikTok vuelve a definir su paleta en elementos con data-tux-color-scheme.
      tema.textContent = `html:root, [data-tux-color-scheme], [data-theme] { ${vars} }\n${FIJO}`;
    }
    if (!tema.isConnected) (document.head || document.documentElement).appendChild(tema);
  };

  // Se pinta al cargar y un par de veces más (TikTok carga CSS por partes).
  // Coste: una lectura de variables, sin observar el DOM.
  let pendiente = 0;
  const pintarLuego = (ms) => {
    clearTimeout(pendiente);
    pendiente = setTimeout(pintar, ms);
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", pintar, { once: true });
  } else {
    pintar();
  }
  window.addEventListener("load", () => {
    pintar();
    setTimeout(pintar, 3000);
  });
  // Cambio de tema o nuevas hojas de estilo (navegación interna): re-pintar.
  // Ojo: este script corre antes de que exista <html>, por eso se espera a DOMContentLoaded.
  document.addEventListener("DOMContentLoaded", () => {
    new MutationObserver(() => pintarLuego(400)).observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme", "class"],
    });
    new MutationObserver((ms) => {
      if (ms.some((m) => [...m.addedNodes].some((n) => n.tagName === "LINK" || n.tagName === "STYLE"))) {
        pintarLuego(400);
      }
    }).observe(document.head, { childList: true });
  });

  // --- Pantalla completa: botón visible para salir (lo activa Rust) ---
  // Aparece al entrar y cada vez que el ratón se acerca al borde superior.
  let salir = null;
  let ocultar = 0;
  const mostrarSalir = () => {
    if (!salir) return;
    salir.style.opacity = "1";
    salir.style.pointerEvents = "auto";
    clearTimeout(ocultar);
    ocultar = setTimeout(() => {
      if (salir && !salir.matches(":hover")) {
        salir.style.opacity = "0";
        salir.style.pointerEvents = "none";
      }
    }, 2500);
  };
  const cercaDeArriba = (e) => {
    if (e.clientY < 80) mostrarSalir();
  };
  window.__tikrustFull = (activa) => {
    if (activa && !salir) {
      salir = document.createElement("button");
      salir.textContent = "✕  Salir de pantalla completa  (Esc)";
      salir.style.cssText = `
        position: fixed; top: 16px; left: 50%; transform: translateX(-50%);
        z-index: 2147483647; padding: 10px 18px; border: 0; border-radius: 500px;
        background: rgba(18,18,18,.92); color: #fff; cursor: pointer;
        font: 600 14px "Segoe UI", system-ui, sans-serif;
        box-shadow: 0 4px 16px rgba(0,0,0,.5); transition: opacity .25s, background .15s;
      `;
      salir.onmouseenter = () => (salir.style.background = "#1ed760", salir.style.color = "#000");
      salir.onmouseleave = () => (salir.style.background = "rgba(18,18,18,.92)", salir.style.color = "#fff", mostrarSalir());
      salir.onclick = () => window.ipc.postMessage("fullscreen");
      document.body.appendChild(salir);
      document.addEventListener("mousemove", cercaDeArriba, { passive: true });
      mostrarSalir();
    } else if (!activa && salir) {
      clearTimeout(ocultar);
      salir.remove();
      salir = null;
      document.removeEventListener("mousemove", cercaDeArriba);
    }
  };

  // --- Pausa/reanudación al minimizar (lo llama Rust) ---
  let pausados = [];
  window.__tikrustPause = () => {
    pausados = [...document.querySelectorAll("video, audio")].filter((m) => !m.paused);
    pausados.forEach((m) => m.pause());
  };
  window.__tikrustResume = () => {
    pausados.forEach((m) => m.play().catch(() => {}));
    pausados = [];
  };
})();
