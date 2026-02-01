use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::process;

// Codes de sortie Nagios
const STATE_OK: i32 = 0;
const STATE_WARNING: i32 = 1;
const STATE_CRITICAL: i32 = 2;
const STATE_UNKNOWN: i32 = 3;

#[derive(Debug)]
struct Args {
    directory: PathBuf,
    warning: u64,
    critical: u64,
}

#[derive(Debug)]
struct FileAge {
    name: String,
    age_minutes: u64,
}

fn parse_args() -> Result<Args, String> {
    let args: Vec<String> = std::env::args().collect();
    
    let mut directory: Option<PathBuf> = None;
    let mut warning: u64 = 15;
    let mut critical: u64 = 15;
    
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-d" | "--directory" => {
                if i + 1 < args.len() {
                    directory = Some(PathBuf::from(&args[i + 1]));
                    i += 2;
                } else {
                    return Err("Option -d/--directory nécessite un argument".to_string());
                }
            },
            "-w" | "--warning" => {
                if i + 1 < args.len() {
                    warning = args[i + 1].parse()
                        .map_err(|_| "La valeur warning doit être un nombre".to_string())?;
                    i += 2;
                } else {
                    return Err("Option -w/--warning nécessite un argument".to_string());
                }
            },
            "-c" | "--critical" => {
                if i + 1 < args.len() {
                    critical = args[i + 1].parse()
                        .map_err(|_| "La valeur critical doit être un nombre".to_string())?;
                    i += 2;
                } else {
                    return Err("Option -c/--critical nécessite un argument".to_string());
                }
            },
            "-h" | "--help" => {
                print_usage();
                process::exit(STATE_OK);
            },
            _ => {
                return Err(format!("Option inconnue: {}", args[i]));
            }
        }
    }
    
    let directory = directory.ok_or("Le paramètre -d/--directory est obligatoire".to_string())?;
    
    if warning > critical {
        return Err("La valeur warning doit être inférieur ou égale à critical".to_string());
    }
    
    Ok(Args {
        directory,
        warning,
        critical,
    })
}

fn print_usage() {
    println!("Usage: check_file_age -d <directory> [-w <warning>] [-c <critical>]");
    println!();
    println!("Options:");
    println!("  -d, --directory <path>    Chemin du dossier à vérifier (obligatoire)");
    println!("  -w, --warning <minutes>   Seuil d'avertissement en minutes (défaut: 15)");
    println!("  -c, --critical <minutes>  Seuil critique en minutes (défaut: 15)");
    println!("  -h, --help                Afficher cette aide");
    println!();
    println!("Le plugin vérifie que tous les fichiers du dossier ont été modifiés");
    println!("récemment (âge < seuil). Les valeurs de seuil sont en minutes.");
}

fn check_directory(args: &Args) -> (i32, String) {
    // Vérifier que le dossier existe
    if !args.directory.exists() {
        return (
            STATE_UNKNOWN,
            format!("UNKNOWN - Le dossier n'existe pas: {:?}", args.directory)
        );
    }
    
    if !args.directory.is_dir() {
        return (
            STATE_UNKNOWN,
            format!("UNKNOWN - Le chemin n'est pas un dossier: {:?}", args.directory)
        );
    }
    
    // Lire les fichiers du dossier
    let entries = match fs::read_dir(&args.directory) {
        Ok(entries) => entries,
        Err(e) => {
            return (
                STATE_UNKNOWN,
                format!("UNKNOWN - Impossible de lire le dossier {:?}: {}", args.directory, e)
            );
        }
    };
    
    let now = SystemTime::now();
    let mut files_age: Vec<FileAge> = Vec::new();
    
    // Parcourir les fichiers
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        
        let path = entry.path();
        
        // Ignorer les sous-dossiers
        if !path.is_file() {
            continue;
        }
        
        // Récupérer les métadonnées
        let metadata = match fs::metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        
        // Récupérer la date de modification
        let modified = match metadata.modified() {
            Ok(m) => m,
            Err(_) => continue,
        };
        
        // Calculer l'âge en minutes
        let duration = match now.duration_since(modified) {
            Ok(d) => d,
            Err(_) => continue,
        };
        
        let age_minutes = duration.as_secs() / 60;
        
        let filename = path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        
        files_age.push(FileAge {
            name: filename,
            age_minutes,
        });
    }
    
    // Si aucun fichier dans le dossier
    if files_age.is_empty() {
        return (
            STATE_OK,
            format!("OK - Aucun fichier dans le dossier: {:?}", args.directory)
        );
    }
    
    // Vérifier les seuils
    let mut critical_files: Vec<&FileAge> = Vec::new();
    let mut warning_files: Vec<&FileAge> = Vec::new();
    
    for file in &files_age {
        if file.age_minutes > args.critical {
            critical_files.push(file);
        } else if file.age_minutes > args.warning {
            warning_files.push(file);
        }
    }
    
    // Construire le message de sortie
    if !critical_files.is_empty() {
        let files_list: Vec<String> = critical_files.iter()
            .map(|f| format!("{} ({}min)", f.name, f.age_minutes))
            .collect();
        
        return (
            STATE_CRITICAL,
            format!(
                "CRITICAL - Fichiers trop anciens (>{} min) dans {:?}: {}",
                args.critical,
                args.directory,
                files_list.join(", ")
            )
        );
    }
    
    if !warning_files.is_empty() {
        let files_list: Vec<String> = warning_files.iter()
            .map(|f| format!("{} ({}min)", f.name, f.age_minutes))
            .collect();
        
        return (
            STATE_WARNING,
            format!(
                "WARNING - Fichiers anciens (>{} min) dans {:?}: {}",
                args.warning,
                args.directory,
                files_list.join(", ")
            )
        );
    }
    
    // Tous les fichiers sont OK
    let max_age = files_age.iter()
        .map(|f| f.age_minutes)
        .max()
        .unwrap_or(0);
    
    (
        STATE_OK,
        format!(
            "OK - Tous les fichiers sont récents dans {:?} ({} fichier(s), âge max: {} min)",
            args.directory,
            files_age.len(),
            max_age
        )
    )
}

fn main() {
    // Parser les arguments
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            println!("UNKNOWN - Erreur de paramètres: {}", e);
            println!();
            print_usage();
            process::exit(STATE_UNKNOWN);
        }
    };
    
    // Vérifier le dossier
    let (exit_code, message) = check_directory(&args);
    
    // Afficher le résultat et sortir
    println!("{}", message);
    process::exit(exit_code);
}