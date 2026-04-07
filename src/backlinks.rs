use std::env;
use std::path::Path;

pub fn vault_dir() -> String {
    env::var("AGENDA_VAULT_DIR").expect("AGENDA_VAULT_DIR environment variable not set")
}

pub fn scan_vault_files(vault_path: &Path) -> Vec<String> {
    let entries = vault_path
        .read_dir()
        .expect("Failed to read vault directory");
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map_or(false, |ext| ext == "md"))
        .filter_map(|e| {
            e.path()
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
        })
        .collect()
}

pub fn generate_backlinks(vault_path: &str, target_filename: &str) -> Result<(), String> {
    let vault = Path::new(vault_path);
    if !vault.exists() {
        return Err(format!("Invalid vault path: {}", vault_path));
    }

    let target_path = vault.join(format!("{}.md", target_filename));
    if !target_path.exists() {
        return Err(format!("Missing target file: {}.md", target_filename));
    }

    println!(
        "Generating backlinks for {} in {}",
        target_filename, vault_path
    );
    println!("Target path: {:?}", target_path);

    Ok(())
}

pub fn run(target_filename: Option<&str>) {
    let vault_path = vault_dir();
    let vault = Path::new(&vault_path);

    if let Some(target) = target_filename {
        match generate_backlinks(&vault_path, target) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
    } else {
        let files = scan_vault_files(vault);
        println!("Processing {} files in vault", files.len());
        for filename in files {
            match generate_backlinks(&vault_path, &filename) {
                Ok(()) => {}
                Err(e) => {
                    eprintln!("Error generating backlinks for {}: {}", filename, e);
                }
            }
        }
    }
}
