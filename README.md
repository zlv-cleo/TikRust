<p align="center">
  <img src="assets/tikrust.png" alt="TikRust" width="96" height="96">
</p>

<h1 align="center">TikRust</h1>

<p align="center">
  <strong>TikTok en su propia ventana del escritorio, en un solo .exe de menos de 1 MB.</strong><br>
  Hecho en Rust con WebView2 (<code>wry</code> + <code>tao</code>). Solo Windows 10/11.
</p>

---

TikRust es una ventana propia para la web de TikTok, para verlo más cómodo que en una pestaña
del navegador. No es un navegador entero: solo hay una barra superior oscura con lo necesario
y la web de TikTok debajo. Es un solo archivo de menos de 1 MB y bloquea rastreadores.

## Qué tiene

- **Barra superior propia** con aspecto de Spotify: botones de ventana tipo macOS (cerrar,
  minimizar, maximizar), atrás, adelante, inicio, buscador, recargar, siempre encima y pantalla completa.
- **Colores verdes:** dentro de TikTok, el rosa se cambia por el verde de Spotify (`#1ed760`).
- **Bloqueo de rastreadores:** la analítica y la telemetría no llegan ni a conectarse (ver [Privacidad](#privacidad)).
- **Pantalla completa de verdad:** con F11 desaparece la barra y solo queda el video.
- **Siempre encima:** deja TikTok flotando sobre otras ventanas (F9).
- **Recuerda la ventana:** tamaño y posición se guardan entre sesiones, y la sesión de TikTok sigue iniciada.
- **Pausa al minimizar:** el video se para y la página se suspende; al volver, sigue donde estaba.
- **Un solo archivo:** `tikrust.exe` lleva el icono dentro y se puede copiar a cualquier carpeta.

## ¿Gasta menos que el navegador?

No, y no es la idea. TikRust usa el mismo motor que Microsoft Edge (WebView2), así que gasta
más o menos lo mismo que tener TikTok abierto en el navegador. No está pensado para bajar el
consumo, sino para ser **una forma más cómoda de ver TikTok**: en su propia ventana, sin
pestañas ni barras del navegador, con atajos, pantalla completa de verdad y la opción de
dejarlo siempre encima mientras haces otra cosa.

## Atajos

| Tecla | Acción |
|---|---|
| ↑ / ↓ | Video anterior / siguiente (de la propia web) |
| F11 | Pantalla completa (oculta la barra; arriba aparece un botón para salir) |
| Esc | Salir de pantalla completa |
| F9 | Ventana siempre encima (el botón se pone verde) |
| F5 | Recargar |
| Alt+← / Alt+→ | Atrás / adelante |

## Opciones al abrir

| Opción | Qué hace |
|---|---|
| `tikrust.exe --url=https://www.tiktok.com/@usuario` | Abre otra página al iniciar |
| `tikrust.exe --sin-bloqueo` | Desactiva el bloqueo de rastreadores (por si algo deja de cargar) |

## Compilar

Necesitas:

- [Rust](https://rustup.rs) con el toolchain **MSVC** (`x86_64-pc-windows-msvc`).
- Visual Studio Build Tools con **Desarrollo de escritorio con C++**.
- El runtime de WebView2 (ya viene con Windows 10/11).

```powershell
git clone https://github.com/zlv-cleo/TikRust.git
cd TikRust
cargo build --release
.\target\release\tikrust.exe
```

### Instalador

En [`setup/`](setup) hay un instalador propio, también en Rust. No usa programas externos ni pide
permisos de administrador. Copia `tikrust.exe` dentro de sí mismo, lo instala, crea el acceso
directo y se registra en "Aplicaciones instaladas" de Windows para poder desinstalarlo.

```powershell
cargo build --release            # primero la app
cd setup
cargo build --release            # genera setup\target\release\TikRust-Setup.exe
```

Se instala en `%LOCALAPPDATA%\Programs\TikRust`. Para instalar sin diálogos usa `TikRust-Setup.exe /S`,
y para desinstalar sin diálogos `uninstall.exe --uninstall /S`. Al desinstalar en modo silencioso se
conservan tu sesión y tus datos.

## Cómo funciona

```
┌────────────────────────── tikrust.exe (Rust: tao + wry) ──────────────────────────┐
│  Ventana sin marco de Windows                                                     │
│  ┌──────────────── WebView 1: src/barra.html ────────────────┐                    │
│  │  botones, buscador…  ── IPC ──▶  comandos en Rust          │                    │
│  └────────────────────────────────────────────────────────────┘                    │
│  ┌──────────────── WebView 2: tiktok.com ─────────────────────┐                    │
│  │  + src/pagina.js inyectado: atajos, colores verdes, pausa  │                    │
│  └────────────────────────────────────────────────────────────┘                    │
└───────────────────────────────────────────────────────────────────────────────────┘
```

Son dos WebView en la misma ventana: arriba la barra (un HTML propio) y debajo TikTok.
Los botones y los atajos mandan comandos a Rust por IPC, y Rust mueve la ventana, cambia de
página, pone la pantalla completa o suspende la página.

| Archivo | Qué hace |
|---|---|
| [`src/main.rs`](src/main.rs) | Ventana, las dos vistas (barra + TikTok), comandos y suspensión |
| [`src/barra.html`](src/barra.html) | Barra superior (HTML/CSS, colores estilo Spotify) |
| [`src/pagina.js`](src/pagina.js) | Se inyecta en TikTok: atajos, colores verdes, botón de salir de pantalla completa y pausa |
| [`src/blocklist.rs`](src/blocklist.rs) | Dominios de rastreo bloqueados |
| [`src/state.rs`](src/state.rs) | Carpeta de datos y tamaño de la ventana |
| [`build.rs`](build.rs) | Mete el icono y el nombre dentro del .exe |
| [`assets/`](assets) | Icono |

## Privacidad

- La sesión, las cookies, la caché y el tamaño de la ventana se guardan solo en tu PC, en
  `%LOCALAPPDATA%\TikRust`. Para cerrar sesión del todo, borra esa carpeta.
- TikRust no manda nada a ningún sitio aparte de lo que carga la propia web de TikTok.
- Se bloquean Google Analytics, Tag Manager, DoubleClick, el píxel de Facebook, Bing, Clarity,
  Hotjar, Scorecard y la analítica y telemetría de TikTok (`analytics.tiktok.com`, `mon*`/`mcs*`
  de `tiktokv.com`…). Nunca se bloquean los dominios que sirven la web o los videos.

## Aviso

TikRust es un proyecto personal sin relación con TikTok ni ByteDance. Solo muestra la web
pública de TikTok (www.tiktok.com) en su propia ventana; todo el contenido es de TikTok y de sus creadores.
