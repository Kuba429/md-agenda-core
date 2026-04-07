use regex::Regex;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

pub static LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]]+)\]\]").unwrap());

pub static BLOCK_START_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)[-*] ").unwrap());

pub static BACKLINKS_SECTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!-- BACKLINKS:START -->.*?<!-- BACKLINKS:END -->").unwrap());

#[derive(Debug, Clone)]
pub struct Link {
    pub target: String,
}

impl Link {
    pub fn from_capture(capture: &str) -> Self {
        Link {
            target: capture.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Block {
    pub source_file: String,
    pub indent_level: usize,
    pub lines: Vec<String>,
}

impl Block {
    pub fn new(source_file: &str, indent_level: usize, lines: Vec<String>) -> Self {
        Block {
            source_file: source_file.to_string(),
            indent_level,
            lines,
        }
    }

    pub fn content(&self) -> String {
        self.lines.join("\n")
    }

    pub fn extract_links(&self) -> Vec<Link> {
        let content = self.content();
        LINK_RE
            .captures_iter(&content)
            .filter_map(|cap| cap.get(1))
            .map(|m| Link::from_capture(m.as_str()))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct Backlink {
    pub source_file: String,
    pub blocks: Vec<Block>,
}

impl Backlink {
    pub fn new(source_file: &str) -> Self {
        Backlink {
            source_file: source_file.to_string(),
            blocks: Vec::new(),
        }
    }

    pub fn add_block(&mut self, block: Block) {
        self.blocks.push(block);
    }
}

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

pub fn read_file_content(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("Failed to read file {:?}: {}", path, e))
}

pub fn write_file_content(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(|e| format!("Failed to write file {:?}: {}", path, e))
}

pub fn remove_existing_section(content: &str) -> String {
    let removed = BACKLINKS_SECTION_RE.replace_all(content, "").to_string();
    let trimmed = removed.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        trimmed.to_string()
    }
}

pub fn build_backlink_section(backlinks: &[Backlink]) -> String {
    let mut section = String::new();
    section.push_str("\n<!-- BACKLINKS:START -->\n\n## Backlinks\n\n");

    if backlinks.is_empty() {
        section.push_str("<!-- BACKLINKS:END -->\n");
        return section;
    }

    for (i, backlink) in backlinks.iter().enumerate() {
        if i > 0 {
            section.push('\n');
        }
        section.push_str("- [[");
        section.push_str(&backlink.source_file);
        section.push_str("]]\n");
        for block in &backlink.blocks {
            for line in &block.lines {
                section.push_str("  ");
                section.push_str(line.trim_end());
                section.push('\n');
            }
        }
    }

    section.push_str("\n<!-- BACKLINKS:END -->\n");
    section
}

pub fn rewrite_file_with_backlinks(path: &Path, backlinks: Vec<Backlink>) -> Result<(), String> {
    let content = read_file_content(path)?;
    let clean_content = remove_existing_section(&content);

    let section = build_backlink_section(&backlinks);
    let section_body = section.trim_start();

    let new_content = if clean_content.is_empty() {
        section_body.to_string()
    } else if clean_content.ends_with('\n') {
        format!("{}{}", clean_content, section_body)
    } else {
        format!("{}\n{}", clean_content, section_body)
    };

    write_file_content(path, &new_content)
}

pub fn skip_backlink_section(content: &str) -> String {
    BACKLINKS_SECTION_RE.replace_all(content, "").to_string()
}

pub fn extract_blocks(content: &str, source_file: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];

        if let Some(captures) = BLOCK_START_RE.captures(line) {
            let indent_level = captures.get(1).map(|m| m.as_str().len()).unwrap_or(0);
            let mut block_lines = vec![line.to_string()];
            i += 1;

            while i < lines.len() {
                let next_line = lines[i];

                if let Some(next_captures) = BLOCK_START_RE.captures(next_line) {
                    let next_indent = next_captures.get(1).map(|m| m.as_str().len()).unwrap_or(0);
                    if next_indent <= indent_level {
                        break;
                    }
                }

                block_lines.push(next_line.to_string());
                i += 1;
            }

            blocks.push(Block::new(source_file, indent_level, block_lines));
        } else {
            i += 1;
        }
    }

    blocks
}

pub fn collect_backlinks(
    vault_path: &Path,
    target_filename: &str,
    files: &[String],
) -> Vec<Backlink> {
    let mut backlinks_map: std::collections::HashMap<String, Backlink> =
        std::collections::HashMap::new();

    for filename in files {
        let file_path = vault_path.join(format!("{}.md", filename));
        if !file_path.exists() {
            continue;
        }

        let content = match read_file_content(&file_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let clean_content = skip_backlink_section(&content);
        let blocks = extract_blocks(&clean_content, filename);

        for block in blocks {
            let links = block.extract_links();
            let links_to_target: Vec<&Link> = links
                .iter()
                .filter(|l| l.target == *target_filename)
                .collect();

            if !links_to_target.is_empty() {
                backlinks_map
                    .entry(filename.clone())
                    .or_insert_with(|| Backlink::new(filename))
                    .add_block(block);
            }
        }
    }

    let mut backlinks: Vec<Backlink> = backlinks_map.into_values().collect();
    backlinks.sort_by(|a, b| a.source_file.cmp(&b.source_file));
    backlinks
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

    let files = scan_vault_files(vault);
    let backlinks = collect_backlinks(vault, target_filename, &files);
    let count = backlinks.len();

    rewrite_file_with_backlinks(&target_path, backlinks)?;

    println!(
        "Generated backlinks for {} ({} sources)",
        target_filename, count
    );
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
