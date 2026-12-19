//! Carpeta de datos y tamaño/posición de la ventana guardados entre sesiones.

use std::{fs, path::PathBuf};

/// %LOCALAPPDATA%\TikRust (perfil de WebView2, cookies, caché).
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("TikRust");
    // Antes se llamaba Vibra: se reaprovecha el perfil (sesión iniciada).
    let old = base.join("Vibra");
    if !dir.exists() && old.exists() {
        let _ = fs::rename(&old, &dir);
    }
    let _ = fs::create_dir_all(&dir);
    dir
}

fn bounds_file() -> PathBuf {
    data_dir().join("ventana.txt")
}

/// Lee "x y ancho alto" (píxeles físicos).
pub fn load_bounds() -> Option<(i32, i32, u32, u32)> {
    let text = fs::read_to_string(bounds_file()).ok()?;
    let mut it = text.split_whitespace();
    let x: i32 = it.next()?.parse().ok()?;
    let y: i32 = it.next()?.parse().ok()?;
    let w: u32 = it.next()?.parse().ok()?;
    let h: u32 = it.next()?.parse().ok()?;
    // Descarta valores raros (p. ej. de un monitor que ya no está conectado).
    (w >= 300 && h >= 400 && x > -500 && y > -500).then_some((x, y, w, h))
}

pub fn save_bounds(x: i32, y: i32, w: u32, h: u32) {
    let _ = fs::write(bounds_file(), format!("{x} {y} {w} {h}"));
}
