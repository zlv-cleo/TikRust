//! TikRust: visor de escritorio ligero para la web de TikTok (Rust + WebView2).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocklist;
mod state;

use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Fullscreen, Icon, Theme, Window, WindowBuilder},
};
use wry::{
    dpi::{PhysicalPosition as WvPos, PhysicalSize as WvSize},
    Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

const START_URL: &str = "https://www.tiktok.com/foryou";
const APP_TITLE: &str = "TikRust";
/// Alto de la barra superior, en píxeles lógicos.
const BAR_HEIGHT: f64 = 56.0;

/// Funciones de Chromium/Edge que no hacen falta para ver videos.
/// Las tres primeras son las que wry desactiva por defecto.
const DISABLED_FEATURES: &str = "msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,BackForwardCache,\
SpareRendererForSitePerProcess";

/// Opciones de Chromium para gastar menos CPU, RAM, red y disco.
const BROWSER_ARGS: &[&str] = &[
    "--autoplay-policy=no-user-gesture-required", // los videos empiezan solos
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--disable-breakpad",
    "--disable-domain-reliability",
    "--no-pings",
    // Recolector de basura de JS más frecuente: menos RAM (recomendado por Microsoft).
    "--js-flags=--scavenger_max_new_space_capacity_mb=8",
    // Ojo: --enable-zero-copy y --enable-gpu-rasterization se probaron y
    // subían ~170 MB la RAM (proceso GPU) sin bajar la CPU: no se usan.
    "--disk-cache-size=268435456", // caché de disco: 256 MB máximo
    // WebRTC sin sockets UDP propios: evita el aviso del Firewall de Windows
    "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
];

enum UserEvent {
    /// Comando desde la barra o desde la página (atajos).
    Command(String),
    /// La página ya pausó sus videos: se puede suspender.
    ReadyToSuspend,
}

fn browser_args(block_trackers: bool) -> String {
    let mut args = format!("--disable-features={DISABLED_FEATURES} {}", BROWSER_ARGS.join(" "));
    if block_trackers {
        args.push_str(&format!(" --host-resolver-rules=\"{}\"", blocklist::host_resolver_rules()));
    }
    // Solo en depuración: probar flags extra sin recompilar (para medir consumo).
    #[cfg(debug_assertions)]
    if let Ok(extra) = std::env::var("TIKRUST_EXTRA_ARGS") {
        args.push(' ');
        args.push_str(&extra);
    }
    args
}

/// Posición de la barra y de TikTok dentro de la ventana (en píxeles físicos).
fn layout(window: &Window, fullscreen: bool) -> (Rect, Rect) {
    let size = window.inner_size();
    let scale = window.scale_factor();
    // Franja de 4 px arriba sin vista encima: ahí la ventana recibe el ratón
    // y se puede redimensionar por el borde superior (no hay marco de Windows).
    let edge = if fullscreen || window.is_maximized() {
        0
    } else {
        (4.0 * scale).round() as u32
    };
    let bar = if fullscreen {
        0
    } else {
        (BAR_HEIGHT * scale).round() as u32
    };
    let rect = |y: u32, h: u32| Rect {
        position: WvPos::new(0, y as i32).into(),
        size: WvSize::new(size.width, h).into(),
    };
    (
        rect(edge, bar),
        rect(edge + bar, size.height.saturating_sub(edge + bar)),
    )
}

/// Nivel de memoria de WebView2. En "bajo", Chromium libera cachés y memoria
/// que no esté usando (Microsoft lo recomienda para vistas inactivas).
fn set_memory_low(webview: &WebView, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows_core::Interface;

    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    if let Ok(wv) = webview.webview().cast::<ICoreWebView2_19>() {
        // SAFETY: llamada COM sobre una interfaz válida, desde el hilo de la ventana.
        let _ = unsafe { wv.SetMemoryUsageTargetLevel(level) };
    }
}

/// Minimizada: oculta, suspende y baja la memoria de WebView2 (0% CPU).
/// Restaurada: lo contrario.
fn set_suspended(webview: &WebView, suspended: bool) {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler,
    };
    use windows_core::Interface;

    let controller = webview.controller();
    let core = webview.webview();
    // SAFETY: llamadas COM sobre interfaces válidas, desde el hilo de la ventana.
    unsafe {
        if suspended {
            let _ = controller.SetIsVisible(false);
            set_memory_low(webview, true);
            if let Ok(wv) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = wv.TrySuspend(&handler);
            }
        } else {
            if let Ok(wv) = core.cast::<ICoreWebView2_3>() {
                let _ = wv.Resume();
            }
            set_memory_low(webview, false);
            let _ = controller.SetIsVisible(true);
        }
    }
}

fn save_window(window: &Window) {
    if window.fullscreen().is_some() || window.is_maximized() || window.is_minimized() {
        return;
    }
    if let Ok(pos) = window.outer_position() {
        let size = window.inner_size();
        state::save_bounds(pos.x, pos.y, size.width, size.height);
    }
}

/// Convierte el texto de búsqueda en una URL de TikTok.
fn search_url(query: &str) -> String {
    let encoded: String = query
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("https://www.tiktok.com/search?q={encoded}")
}

fn ipc_to(proxy: &EventLoopProxy<UserEvent>) -> impl Fn(wry::http::Request<String>) + 'static {
    let proxy = proxy.clone();
    move |req| {
        let _ = proxy.send_event(UserEvent::Command(req.body().clone()));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let url = args
        .iter()
        .find_map(|a| a.strip_prefix("--url="))
        .unwrap_or(START_URL)
        .to_string();
    // `--sin-bloqueo` desactiva el bloqueo de rastreadores (por si algo deja de cargar).
    let block_trackers = !args.iter().any(|a| a == "--sin-bloqueo");

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut builder = WindowBuilder::new()
        .with_title(APP_TITLE)
        .with_theme(Some(Theme::Dark))
        // Sin barra de título de Windows: los botones tipo macOS están en barra.html.
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_background_color((18, 18, 18, 255))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_min_inner_size(LogicalSize::new(340.0, 520.0))
        .with_inner_size(LogicalSize::new(480.0, 860.0));
    if let Some((x, y, w, h)) = state::load_bounds() {
        builder = builder
            .with_position(PhysicalPosition::new(x, y))
            .with_inner_size(PhysicalSize::new(w, h));
    }
    let window = builder.build(&event_loop)?;
    let (bar_rect, page_rect) = layout(&window, false);

    // Ambas vistas comparten el mismo perfil y el mismo proceso de navegador.
    let mut context = WebContext::new(Some(state::data_dir()));
    let browser_args = browser_args(block_trackers);

    let bar = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(include_str!("barra.html"))
        .with_bounds(bar_rect)
        .with_background_color((18, 18, 18, 255))
        .with_ipc_handler(ipc_to(&proxy))
        .with_default_context_menus(false)
        .with_additional_browser_args(&browser_args)
        .build_as_child(&window)?;

    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_bounds(page_rect)
        .with_background_color((0, 0, 0, 255))
        .with_initialization_script(include_str!("pagina.js"))
        .with_ipc_handler(ipc_to(&proxy))
        .with_additional_browser_args(&browser_args)
        .with_focused(true)
        .build_as_child(&window)?;

    // La barra es estática: siempre en memoria baja.
    set_memory_low(&bar, true);

    let mut on_top = false;
    let mut minimized = false;

    fn relayout_views(window: &Window, bar: &WebView, page: &WebView) {
        let full = window.fullscreen().is_some();
        let (b, p) = layout(window, full);
        let _ = bar.set_bounds(b);
        let _ = page.set_bounds(p);
        // En pantalla completa la barra se oculta: la página muestra un botón para salir.
        let _ = page.evaluate_script(&format!("window.__tikrustFull && window.__tikrustFull({full})"));
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let relayout = |window: &Window| relayout_views(window, &bar, &page);

        match event {
            Event::UserEvent(UserEvent::Command(cmd)) => match cmd.as_str() {
                // Botones tipo macOS y arrastre de la barra
                "close" => {
                    save_window(&window);
                    *control_flow = ControlFlow::Exit;
                }
                "minimize" => window.set_minimized(true),
                "maximize" => {
                    window.set_maximized(!window.is_maximized());
                    relayout(&window);
                }
                "drag" => {
                    let _ = window.drag_window();
                }
                "fullscreen" => {
                    let full = window.fullscreen().is_none();
                    window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
                    relayout(&window);
                }
                "escape" if window.fullscreen().is_some() => {
                    window.set_fullscreen(None);
                    relayout(&window);
                }
                "ontop" => {
                    on_top = !on_top;
                    window.set_always_on_top(on_top);
                    let _ = bar.evaluate_script(&format!("tikrust.setState({{ontop:{on_top}}})"));
                }
                "back" => {
                    let _ = page.go_back();
                }
                "forward" => {
                    let _ = page.go_forward();
                }
                "home" => {
                    let _ = page.load_url(START_URL);
                }
                "reload" => {
                    let _ = page.reload();
                }
                other => {
                    if let Some(q) = other.strip_prefix("search:") {
                        let _ = page.load_url(&search_url(q));
                        let _ = page.focus();
                    }
                }
            },
            Event::UserEvent(UserEvent::ReadyToSuspend) => {
                if minimized {
                    set_suspended(&page, true);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let now_minimized = window.is_minimized();
                if now_minimized != minimized {
                    minimized = now_minimized;
                    if minimized {
                        // Primero pausa los videos; al terminar, suspende.
                        let proxy = proxy.clone();
                        let _ = page.evaluate_script_with_callback(
                            "window.__tikrustPause && window.__tikrustPause()",
                            move |_| {
                                let _ = proxy.send_event(UserEvent::ReadyToSuspend);
                            },
                        );
                    } else {
                        set_suspended(&page, false);
                        let _ = page.evaluate_script("window.__tikrustResume && window.__tikrustResume()");
                    }
                }
                if !minimized {
                    relayout(&window);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                save_window(&window);
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::search_url;

    #[test]
    fn busqueda_codificada() {
        assert_eq!(search_url("gatos"), "https://www.tiktok.com/search?q=gatos");
        assert_eq!(
            search_url("café & té"),
            "https://www.tiktok.com/search?q=caf%C3%A9+%26+t%C3%A9"
        );
    }
}
