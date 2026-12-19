//! Instalador de TikRust, sin dependencias externas ni permisos de administrador.
//!
//! - `TikRust-Setup.exe`              instala (o actualiza)
//! - `uninstall.exe --uninstall`      desinstala (copia de este mismo programa)
#![windows_subsystem = "windows"]

use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    process::Command,
};
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, IPersistFile,
            },
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
                REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW,
                RegSetValueExW,
            },
        },
        UI::{
            Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink},
            WindowsAndMessaging::{
                IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
                MESSAGEBOX_STYLE, MessageBoxW,
            },
        },
    },
    core::{Interface, PCWSTR},
};

const APP: &str = "TikRust";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE_NAME: &str = "tikrust.exe";
const UNINSTALLER: &str = "uninstall.exe";
/// La app va dentro del instalador.
static APP_EXE: &[u8] = include_bytes!("../../target/release/tikrust.exe");

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TikRust";
const WEBVIEW2_KEY: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
const WEBVIEW2_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------- utilidades ----------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn wide_path(p: &Path) -> Vec<u16> {
    wide(&p.to_string_lossy())
}

/// Modo silencioso (`/S`): sin diálogos, cada pregunta toma su respuesta por defecto.
static SILENT: AtomicBool = AtomicBool::new(false);

fn silent() -> bool {
    SILENT.load(Ordering::Relaxed)
}

fn message(text: &str, style: MESSAGEBOX_STYLE) -> bool {
    if silent() {
        eprintln!("{text}");
        return false;
    }
    let text = wide(text);
    let title = wide(&format!("{APP} {VERSION}"));
    // SAFETY: cadenas UTF-16 terminadas en 0 que viven durante la llamada.
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), style) == IDYES }
}

fn ask(text: &str, silent_answer: bool) -> bool {
    if silent() {
        return silent_answer;
    }
    message(text, MB_YESNO | MB_ICONQUESTION)
}

fn info(text: &str) {
    message(text, MB_OK | MB_ICONINFORMATION);
}

fn error(text: &str) {
    message(text, MB_OK | MB_ICONERROR);
}

fn env_dir(var: &str) -> PathBuf {
    env::var_os(var).map(PathBuf::from).expect("variable de entorno de Windows ausente")
}

/// %LOCALAPPDATA%\Programs\TikRust
fn install_dir() -> PathBuf {
    env_dir("LOCALAPPDATA").join("Programs").join(APP)
}

/// %LOCALAPPDATA%\TikRust (sesión, caché, ventana)
fn data_dir() -> PathBuf {
    env_dir("LOCALAPPDATA").join(APP)
}

fn start_menu_link() -> PathBuf {
    env_dir("APPDATA")
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join(format!("{APP}.lnk"))
}

/// Escritorio real del usuario (puede estar movido a OneDrive).
fn desktop_link() -> PathBuf {
    // SAFETY: la ruta devuelta se copia y se libera con CoTaskMemFree.
    let desktop = unsafe {
        match SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                PathBuf::from(s)
            }
            Err(_) => env_dir("USERPROFILE").join("Desktop"),
        }
    };
    desktop.join(format!("{APP}.lnk"))
}

// ---------- registro ----------

fn reg_get_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let key = wide(key);
    let value = wide(value);
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: búfer y tamaño válidos; RegGetValueW no escribe más de `size` bytes.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (rc == ERROR_SUCCESS).then(|| {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    })
}

fn webview2_installed() -> bool {
    let ok = |v: Option<String>| v.is_some_and(|v| !v.is_empty() && v != "0.0.0.0");
    ok(reg_get_string(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\WOW6432Node\{WEBVIEW2_KEY}"), "pv"))
        || ok(reg_get_string(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\{WEBVIEW2_KEY}"), "pv"))
        || ok(reg_get_string(HKEY_CURRENT_USER, &format!(r"Software\{WEBVIEW2_KEY}"), "pv"))
}

enum RegValue<'a> {
    Str(&'a str),
    Dword(u32),
}

/// Entrada de "Agregar o quitar programas" (solo para este usuario).
fn register_uninstaller(dir: &Path) -> windows::core::Result<()> {
    let exe = dir.join(EXE_NAME);
    let uninstall = format!("\"{}\" --uninstall", dir.join(UNINSTALLER).display());
    let size_kb = (APP_EXE.len() / 1024) as u32;
    let exe_s = exe.to_string_lossy().into_owned();
    let dir_s = dir.to_string_lossy().into_owned();
    let values = [
        ("DisplayName", RegValue::Str(APP)),
        ("DisplayVersion", RegValue::Str(VERSION)),
        ("Publisher", RegValue::Str(APP)),
        ("DisplayIcon", RegValue::Str(&exe_s)),
        ("InstallLocation", RegValue::Str(&dir_s)),
        ("UninstallString", RegValue::Str(&uninstall)),
        ("QuietUninstallString", RegValue::Str(&uninstall)),
        ("NoModify", RegValue::Dword(1)),
        ("NoRepair", RegValue::Dword(1)),
        ("EstimatedSize", RegValue::Dword(size_kb)),
    ];

    let key = wide(UNINSTALL_KEY);
    let mut hkey = HKEY::default();
    // SAFETY: llamadas al registro con cadenas válidas; la clave se cierra al final.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .ok()?;
        for (name, value) in values {
            let name = wide(name);
            let rc = match value {
                RegValue::Str(s) => {
                    let data = wide(s);
                    let bytes = std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 2);
                    RegSetValueExW(hkey, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes))
                }
                RegValue::Dword(n) => {
                    RegSetValueExW(hkey, PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&n.to_le_bytes()))
                }
            };
            if rc != ERROR_SUCCESS {
                let _ = RegCloseKey(hkey);
                return rc.ok();
            }
        }
        let _ = RegCloseKey(hkey);
    }
    Ok(())
}

fn unregister_uninstaller() {
    let key = wide(UNINSTALL_KEY);
    // SAFETY: cadena válida; si la clave no existe, no pasa nada.
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()));
    }
}

// ---------- accesos directos ----------

fn create_shortcut(link: &Path, target: &Path) -> windows::core::Result<()> {
    if let Some(parent) = link.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let target_w = wide_path(target);
    let workdir_w = wide_path(target.parent().unwrap_or(Path::new(".")));
    let desc_w = wide("Visor de escritorio ligero para TikTok");
    let link_w = wide_path(link);
    // SAFETY: objeto COM ShellLink en este hilo (COM ya inicializado en main).
    unsafe {
        let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell_link.SetPath(PCWSTR(target_w.as_ptr()))?;
        shell_link.SetWorkingDirectory(PCWSTR(workdir_w.as_ptr()))?;
        shell_link.SetDescription(PCWSTR(desc_w.as_ptr()))?;
        shell_link.SetIconLocation(PCWSTR(target_w.as_ptr()), 0)?;
        shell_link.cast::<IPersistFile>()?.Save(PCWSTR(link_w.as_ptr()), true)?;
    }
    Ok(())
}

// ---------- procesos ----------

fn app_running() -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {EXE_NAME}"), "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(EXE_NAME))
        .unwrap_or(false)
}

/// Si TikRust está abierta, pide permiso para cerrarla. Devuelve false si el usuario no quiere.
fn close_app_if_running() -> bool {
    if !app_running() {
        return true;
    }
    if !ask(&format!("{APP} está abierta. ¿Cerrarla para continuar?"), true) {
        return false;
    }
    let _ = Command::new("taskkill")
        .args(["/IM", EXE_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(800));
    true
}

// ---------- instalar ----------

fn install() -> Result<(), String> {
    let dir = install_dir();

    if !webview2_installed() {
        if ask(&format!(
            "{APP} necesita Microsoft Edge WebView2 Runtime y no está instalado.\n\n\
             ¿Abrir la página de descarga de Microsoft? Después vuelve a abrir este instalador."
        ), false) {
            let _ = Command::new("explorer").arg(WEBVIEW2_URL).spawn();
        }
        return Ok(());
    }

    let update = dir.join(EXE_NAME).exists();
    let question = if update {
        format!("{APP} ya está instalada. ¿Actualizarla a la versión {VERSION}?\n\nTu sesión y ajustes se conservan.")
    } else {
        format!("Se instalará {APP} {VERSION} en:\n{}\n\nNo necesita permisos de administrador. ¿Continuar?", dir.display())
    };
    if !ask(&question, true) || !close_app_if_running() {
        return Ok(());
    }

    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    let exe = dir.join(EXE_NAME);
    fs::write(&exe, APP_EXE).map_err(|e| format!("No se pudo copiar {EXE_NAME}: {e}"))?;

    // El desinstalador es una copia de este mismo programa.
    let me = env::current_exe().map_err(|e| e.to_string())?;
    fs::copy(&me, dir.join(UNINSTALLER)).map_err(|e| format!("No se pudo crear el desinstalador: {e}"))?;

    create_shortcut(&start_menu_link(), &exe).map_err(|e| format!("Acceso directo del menú Inicio: {e}"))?;
    let desktop = desktop_link();
    if desktop.exists() || (!update && ask("¿Crear un acceso directo en el escritorio?", false)) {
        create_shortcut(&desktop, &exe).map_err(|e| format!("Acceso directo del escritorio: {e}"))?;
    }
    register_uninstaller(&dir).map_err(|e| format!("Registro del desinstalador: {e}"))?;

    if ask(&format!("{APP} {VERSION} se instaló correctamente.\n\n¿Abrirla ahora?"), false) {
        let _ = Command::new(&exe).current_dir(&dir).spawn();
    }
    Ok(())
}

// ---------- desinstalar ----------

fn uninstall() -> Result<(), String> {
    let dir = install_dir();
    if !ask(&format!("¿Desinstalar {APP}?"), true) || !close_app_if_running() {
        return Ok(());
    }

    let _ = fs::remove_file(start_menu_link());
    let _ = fs::remove_file(desktop_link());
    unregister_uninstaller();
    let _ = fs::remove_file(dir.join(EXE_NAME));

    let data = data_dir();
    if data.exists()
        && ask("¿Borrar también tus datos de TikRust?\n(sesión de TikTok iniciada, caché y tamaño de la ventana)", false)
    {
        let _ = fs::remove_dir_all(&data);
    }

    // Este programa no puede borrarse a sí mismo mientras corre:
    // un cmd oculto borra la carpeta un par de segundos después de salir.
    let _ = Command::new("cmd")
        .raw_arg(format!(
            "/C timeout /T 2 /NOBREAK >NUL & rmdir /S /Q \"{}\"",
            dir.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    info(&format!("{APP} se desinstaló correctamente."));
    Ok(())
}

fn main() {
    // SAFETY: inicializa COM una vez en el hilo principal (para los accesos directos).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = env::args().skip(1).collect();
    SILENT.store(
        args.iter().any(|a| a.eq_ignore_ascii_case("/S") || a == "--silent"),
        Ordering::Relaxed,
    );
    let result = if args.iter().any(|a| a == "--uninstall") {
        uninstall()
    } else {
        install()
    };
    if let Err(e) = result {
        error(&format!("Algo salió mal:\n\n{e}\n\nCierra TikRust y vuelve a intentarlo."));
        std::process::exit(1);
    }
}
