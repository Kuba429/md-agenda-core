use std::env;

pub fn vault_dir() -> String {
    env::var("AGENDA_VAULT_DIR").expect("AGENDA_VAULT_DIR environment variable not set")
}

pub fn default_agenda_file() -> String {
    env::var("AGENDA_DEFAULT_FILE").unwrap_or_else(|_| format!("{}/agenda.md", vault_dir()))
}
