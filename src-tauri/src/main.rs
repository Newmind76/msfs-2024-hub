// Disabilita la finestra della console su Windows in modalità release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::fs::symlink_dir;
use std::path::{Path, PathBuf};

/// Struttura per rappresentare un profilo GSX rilevato sul PC
#[derive(Debug, Serialize, Deserialize)]
pub struct GsxProfile {
    pub icao: String,
    pub file_name: String,
    pub full_path: String,
    pub has_conflict: bool,
}

/// Risultato generico delle operazioni del backend
#[derive(Debug, Serialize)]
pub struct OpResult {
    pub ok: bool,
    pub message: String,
}

/// Cerca automaticamente la cartella `Community` leggendo `UserCfg.opt` di MSFS 2024
#[tauri::command]
fn detect_community_path() -> Result<String, String> {
    let appdata = std::env::var("LOCALAPPDATA")
        .map_err(|_| "Impossibile leggere la variabile LOCALAPPDATA".to_string())?;

    // Percorsi standard di MSFS 2024 (Microsoft Store / Steam)
    let candidates = [
        format!(
            r"{}\Packages\Microsoft.Limitless_8wekyb3d8bbwe\LocalCache\UserCfg.opt",
            appdata
        ),
        format!(
            r"{}\Microsoft Flight Simulator 2024\UserCfg.opt",
            std::env::var("APPDATA").unwrap_or_default()
        ),
    ];

    for cfg_path in candidates {
        if Path::new(&cfg_path).exists() {
            if let Ok(content) = fs::read_to_string(&cfg_path) {
                for line in content.lines() {
                    if line.trim_start().starts_with("InstalledPackagesPath") {
                        if let Some(start) = line.find('"') {
                            if let Some(end) = line.rfind('"') {
                                if end > start {
                                    let base = &line[start + 1..end];
                                    let community = Path::new(base).join("Community");
                                    return Ok(community.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Err("UserCfg.opt non trovato. Seleziona manualmente la cartella Community.".to_string())
}

/// Crea un collegamento simbolico (Symlink) di una cartella addon dentro `Community`
#[tauri::command]
fn enable_addon_symlink(source_dir: String, community_dir: String, link_name: String) -> OpResult {
    let src = Path::new(&source_dir);
    let dst = Path::new(&community_dir).join(&link_name);

    if !src.exists() {
        return OpResult {
            ok: false,
            message: format!("Cartella sorgente non trovata: {}", source_dir),
        };
    }

    if dst.exists() {
        return OpResult {
            ok: true,
            message: format!("Il collegamento '{}' è già presente in Community.", link_name),
        };
    }

    // Richiede Modalità Sviluppatore attiva su Windows oppure avvio come Amministratore
    match symlink_dir(src, &dst) {
        Ok(_) => OpResult {
            ok: true,
            message: format!("Symlink creato per '{}'", link_name),
        },
        Err(e) => OpResult {
            ok: false,
            message: format!(
                "Errore creazione symlink ({}). Verifica la Modalità Sviluppatore di Windows.",
                e
            ),
        },
    }
}

/// Rimuove il collegamento simbolico (Symlink) dalla cartella `Community` senza cancellare i file originali
#[tauri::command]
fn disable_addon_symlink(community_dir: String, link_name: String) -> OpResult {
    let dst = Path::new(&community_dir).join(&link_name);

    if !dst.exists() {
        return OpResult {
            ok: true,
            message: format!("'{}' non era attivo in Community.", link_name),
        };
    }

    match fs::remove_dir(&dst) {
        Ok(_) => OpResult {
            ok: true,
            message: format!("Symlink rimosso per '{}'", link_name),
        },
        Err(e) => OpResult {
            ok: false,
            message: format!("Impossibile rimuovere il symlink: {}", e),
        },
    }
}

/// Scansiona la cartella GSX Pro (`%APPDATA%\virtuali\GSX\MSFS`) e segnala eventuali doppi .ini per lo stesso ICAO
#[tauri::command]
fn scan_gsx_profiles() -> Result<Vec<GsxProfile>, String> {
    let appdata = std::env::var("APPDATA")
        .map_err(|_| "Impossibile leggere la variabile APPDATA".to_string())?;
    let gsx_dir = PathBuf::from(appdata).join("virtuali").join("GSX").join("MSFS");

    if !gsx_dir.exists() {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(&gsx_dir)
        .map_err(|e| format!("Errore lettura cartella GSX: {}", e))?;

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut raw_files: Vec<(String, String, String)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("ini") {
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();

            // Estrae i primi 4 caratteri come codice ICAO (es. LIMC da limc-aerosoft.ini)
            let icao = file_name
                .chars()
                .take(4)
                .collect::<String>()
                .to_uppercase();

            *counts.entry(icao.clone()).or_insert(0) += 1;
            raw_files.push((icao, file_name, path.to_string_lossy().to_string()));
        }
    }

    let profiles = raw_files
        .into_iter()
        .map(|(icao, file_name, full_path)| {
            let has_conflict = counts.get(&icao).copied().unwrap_or(0) > 1;
            GsxProfile {
                icao,
                file_name,
                full_path,
                has_conflict,
            }
        })
        .collect();

    Ok(profiles)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            detect_community_path,
            enable_addon_symlink,
            disable_addon_symlink,
            scan_gsx_profiles
        ])
        .run(tauri::generate_context!())
        .expect("Errore durante l'avvio di MSFS 2024 Hub");
}
