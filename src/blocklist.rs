//! Bloqueo de rastreadores y telemetría.
//!
//! Se hace con `--host-resolver-rules`: Chromium ni siquiera resuelve estos
//! dominios, así que no cuesta nada por petición. Nunca se bloquean los
//! dominios que sirven la web o los videos (tiktok.com, tiktokcdn.com...).

/// Patrones de host bloqueados (`*` = cualquier texto).
const BLOCKED: &[&str] = &[
    // Analítica y publicidad de terceros
    "google-analytics.com",
    "*.google-analytics.com",
    "*.googletagmanager.com",
    "*.googlesyndication.com",
    "*.googleadservices.com",
    "*.doubleclick.net",
    "connect.facebook.net",
    "bat.bing.com",
    "*.clarity.ms",
    "*.hotjar.com",
    "*.scorecardresearch.com",
    // Píxel y analítica de anuncios de TikTok
    "analytics.tiktok.com",
    "analytics-sg.tiktok.com",
    // Telemetría de TikTok (monitorización y registro de eventos)
    "mon*.tiktokv.com",
    "mcs*.tiktokv.com",
    "mon*.tiktokv.us",
    "mcs*.tiktokv.us",
    "mon*.tiktokw.us",
    "mcs*.tiktokw.us",
    "mon*.tiktokv.eu",
    "mcs*.tiktokv.eu",
];

/// Valor para `--host-resolver-rules`.
pub fn host_resolver_rules() -> String {
    BLOCKED
        .iter()
        .map(|p| format!("MAP {p} ~NOTFOUND"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Mismo criterio que Chromium (`*` = cualquier secuencia). Solo para los tests.
#[cfg(test)]
fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((pre, rest)) => {
            text.starts_with(pre)
                && (pre.len()..=text.len()).any(|i| glob(rest, &text[i..]))
        }
    }
}

#[cfg(test)]
fn is_blocked(host: &str) -> bool {
    BLOCKED.iter().any(|p| glob(p, host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloquea_rastreadores() {
        for host in [
            "www.google-analytics.com",
            "google-analytics.com",
            "mcs-va.tiktokv.com",
            "mon.tiktokv.com",
            "mon-va.tiktokv.com",
            "analytics.tiktok.com",
            "stats.g.doubleclick.net",
        ] {
            assert!(is_blocked(host), "debería bloquear {host}");
        }
    }

    #[test]
    fn deja_pasar_tiktok_y_videos() {
        for host in [
            "www.tiktok.com",
            "v16-webapp-prime.tiktok.com",
            "p16-sign-va.tiktokcdn.com",
            "im-api.tiktokv.com",
            "webcast.tiktok.com",
            "notgoogle-analytics.com",
        ] {
            assert!(!is_blocked(host), "no debería bloquear {host}");
        }
    }

    #[test]
    fn reglas_bien_formadas() {
        let rules = host_resolver_rules();
        assert!(rules.starts_with("MAP google-analytics.com ~NOTFOUND, "));
        assert!(!rules.contains('"'));
    }
}
