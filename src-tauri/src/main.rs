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

/// Struttura per un addon / pacchetto rilevato in Community o librerie esterne
#[derive(Debug, Serialize, Deserialize)]
pub struct ScannedAddon {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    pub store: String,
    pub folder_name: String,
    pub source_path: String,
    pub enabled: bool,
    pub is_symlink: bool,
}

/// Struttura per una livrea rilevata da aircraft.cfg
#[derive(Debug, Serialize, Deserialize)]
pub struct ScannedLivery {
    pub id: String,
    pub airline: String,
    pub aircraft: String,
    pub reg: String,
    pub source: String,
    pub folder_name: String,
    pub enabled: bool,
}

/// Risultato generico delle operazioni del backend
#[derive(Debug, Serialize)]
pub struct OpResult {
    pub ok: bool,
    pub message: String,
}

/// Legge un valore stringa semplice da un JSON (manifest.json) senza dipendenze extra
fn extract_json_string(content: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let idx = content.find(&pattern)?;
    let rest = &content[idx + pattern.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

/// Determina categoria e store probabile dal nome cartella / titolo
fn classify_package(name: &str, folder: &str) -> (String, String) {
    let lower = format!("{} {}", name, folder).to_lowercase();

    let category = if lower.contains("liver")
        || lower.contains("livery")
        || lower.contains("paint")
        || lower.contains("repain")
    {
        "Livree"
    } else if lower.contains("aircraft")
        || lower.contains("a320")
        || lower.contains("a350")
        || lower.contains("737")
        || lower.contains("777")
        || lower.contains("787")
        || lower.contains("fenix")
        || lower.contains("pmdg")
        || lower.contains("ifly")
    {
        "Aerei"
    } else if lower.contains("navigraph")
        || lower.contains("gsx")
        || lower.contains("fsuipc")
        || lower.contains("toolbar")
        || lower.contains("utility")
    {
        "Utility"
    } else {
        "Scenari"
    };

    let store = if lower.contains("orbx") {
        "Orbx"
    } else if lower.contains("inibuilds") {
        "iniBuilds"
    } else if lower.contains("contrail") {
        "Contrail"
    } else if lower.contains("aerosoft") {
        "Aerosoft"
    } else if lower.contains("flightsim") {
        "Flightsim.to"
    } else {
        "Locale"
    };

    (category.to_string(), store.to_string())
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

/// Scansiona la cartella Community e le cartelle personalizzate per restituire addon e livree reali
#[tauri::command]
fn scan_library_folders(
    community_dir: String,
    extra_dirs: Vec<String>,
) -> Result<(Vec<ScannedAddon>, Vec<ScannedLivery>), String> {
    let mut addons: Vec<ScannedAddon> = Vec::new();
    let mut liveries: Vec<ScannedLivery> = Vec::new();

    let comm_path = Path::new(&community_dir);
    let mut linked_names: std::collections::HashSet<String> = std::collections::HashSet::new();

    if comm_path.exists() {
        if let Ok(entries) = fs::read_dir(comm_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let folder_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();
                linked_names.insert(folder_name.to_lowercase());

                let manifest_path = path.join("manifest.json");
                let manifest_txt = fs::read_to_string(&manifest_path).unwrap_or_default();
                let title = extract_json_string(&manifest_txt, "title")
                    .unwrap_or_else(|| folder_name.clone());
                let version = extract_json_string(&manifest_txt, "package_version")
                    .unwrap_or_else(|| "Locale".to_string());

                let (category, store) = classify_package(&title, &folder_name);
                let meta = fs::symlink_metadata(&path).ok();
                let is_symlink = meta
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);

                if category == "Livree" {
                    liveries.push(ScannedLivery {
                        id: format!("liv-{}", folder_name),
                        airline: title,
                        aircraft: "MSFS 2024".to_string(),
                        reg: "LOCAL".to_string(),
                        source: store,
                        folder_name,
                        enabled: true,
                    });
                } else {
                    addons.push(ScannedAddon {
                        id: format!("pkg-{}", folder_name),
                        name: title,
                        version,
                        category,
                        store,
                        folder_name,
                        source_path: path.to_string_lossy().to_string(),
                        enabled: true,
                        is_symlink,
                    });
                }
            }
        }
    }

    // Scansiona eventuali cartelle personalizzate esterne
    for dir_str in extra_dirs {
        let dir_path = Path::new(&dir_str);
        if !dir_path.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir_path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let folder_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();

                let manifest_path = path.join("manifest.json");
                let manifest_txt = fs::read_to_string(&manifest_path).unwrap_or_default();
                let title = extract_json_string(&manifest_txt, "title")
                    .unwrap_or_else(|| folder_name.clone());
                let version = extract_json_string(&manifest_txt, "package_version")
                    .unwrap_or_else(|| "Locale".to_string());

                let (category, store) = classify_package(&title, &folder_name);
                let enabled = linked_names.contains(&folder_name.to_lowercase());

                // Cerca eventuali livery title in aircraft.cfg
                let mut found_cfg_livery = false;
                for sub in fs::read_dir(&path).into_iter().flatten().flatten() {
                    let cfg_path = sub.path().join("aircraft.cfg");
                    if cfg_path.exists() {
                        if let Ok(cfg) = fs::read_to_string(&cfg_path) {
                            for line in cfg.lines() {
                                let trimmed = line.trim();
                                if trimmed.to_lowercase().starts_with("title=") {
                                    let l_title = trimmed[6..].trim().trim_matches('"').to_string();
                                    if !l_title.is_empty() {
                                        found_cfg_livery = true;
                                        liveries.push(ScannedLivery {
                                            id: format!("cfg-{}-{}", folder_name, liveries.len()),
                                            airline: l_title,
                                            aircraft: title.clone(),
                                            reg: "CFG".to_string(),
                                            source: store.clone(),
                                            folder_name: folder_name.clone(),
                                            enabled,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                if !found_cfg_livery {
                    addons.push(ScannedAddon {
                        id: format!("ext-{}", folder_name),
                        name: title,
                        version,
                        category,
                        store,
                        folder_name,
                        source_path: path.to_string_lossy().to_string(),
                        enabled,
                        is_symlink: false,
                    });
                }
            }
        }
    }

    Ok((addons, liveries))
}

/// Apre una cartella in Esplora File di Windows
#[tauri::command]
fn open_folder_in_explorer(path: String) -> OpResult {
    let target = Path::new(&path);
    if !target.exists() {
        return OpResult {
            ok: false,
            message: format!("Percorso non trovato: {}", path),
        };
    }

    match std::process::Command::new("explorer.exe").arg(&path).spawn() {
        Ok(_) => OpResult {
            ok: true,
            message: format!("Aperta cartella: {}", path),
        },
        Err(e) => OpResult {
            ok: false,
            message: format!("Errore apertura Esplora File: {}", e),
        },
    }
}

/// Apre il selettore di cartelle nativo di Windows tramite PowerShell e restituisce il percorso scelto
#[tauri::command]
fn pick_folder_dialog(title: Option<String>) -> Result<Option<String>, String> {
    let dlg_title = title
        .unwrap_or_else(|| "Seleziona cartella".to_string())
        .replace('\'', "''");

    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.FolderBrowserDialog; $f.Description = '{}'; $f.ShowNewFolderButton = $true; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.Write($f.SelectedPath) }}",
        dlg_title
    );

    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .output()
        .map_err(|e| format!("Errore apertura selettore cartella: {}", e))?;

    if !output.status.success() {
        return Err("Selezione cartella annullata o non riuscita.".to_string());
    }

    let selected = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(selected))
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
            scan_gsx_profiles,
            scan_library_folders,
            open_folder_in_explorer,
            pick_folder_dialog
        ])
        .run(tauri::generate_context!())
        .expect("Errore durante l'avvio di MSFS 2024 Hub");
}
