//! Privacy guard: Exile Lens never writes key presses to a log.
//!
//! The keyboard hook (`src/input.rs`) sees every key, like the hooks of
//! Awakened PoE Trade and Exiled Exchange 2. This test reads every source
//! file and fails if a log statement (`log::info!`, `logger.write`, ...)
//! mentions a key code or a key press. `InputEvent` has no `Debug`, so it
//! cannot be printed either. See CONVENTIONS.md ("Changing exile-lens").

use std::path::Path;

/// Words that would put a key press into a log line.
const FORBIDDEN: &[&str] = &[
    "vk",
    "vkcode",
    "keycode",
    "inputevent",
    "keydown",
    "key down",
    "keyup",
    "key up",
    "key press",
    "pressed",
];

const LOG_CALLS: &[&str] = &[
    "log::trace!",
    "log::debug!",
    "log::info!",
    "log::warn!",
    "log::error!",
    "logger.write(",
    "eprintln!",
    "println!",
];

/// Every log statement in `src` as (file, line, text), joined across lines.
fn log_statements(src: &Path) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(src).expect("src dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("source file");
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let lines: Vec<&str> = text.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if LOG_CALLS.iter().any(|c| lines[i].contains(c)) {
                let start = i;
                let mut stmt = String::new();
                // A statement ends at the line whose parentheses balance.
                let mut depth = 0i32;
                loop {
                    let line = lines[i];
                    stmt.push_str(line.trim());
                    stmt.push(' ');
                    depth += line.matches('(').count() as i32 - line.matches(')').count() as i32;
                    if depth <= 0 || i + 1 == lines.len() {
                        break;
                    }
                    i += 1;
                }
                out.push((name.clone(), start + 1, stmt));
            }
            i += 1;
        }
    }
    out
}

fn mentions_key_press(stmt: &str) -> Option<&'static str> {
    let lower = stmt.to_lowercase();
    FORBIDDEN.iter().copied().find(|word| {
        lower.match_indices(word).any(|(at, _)| {
            // Whole words only ("vk" must not match inside "invoke").
            let before = lower[..at].chars().next_back();
            let after = lower[at + word.len()..].chars().next();
            let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            !is_word(before) && !is_word(after)
        })
    })
}

#[test]
fn no_log_statement_mentions_key_presses() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let statements = log_statements(&src);
    assert!(
        statements.len() > 20,
        "found only {} log statements: the scanner is broken",
        statements.len()
    );
    let offenders: Vec<String> = statements
        .iter()
        .filter_map(|(file, line, stmt)| {
            mentions_key_press(stmt).map(|w| format!("src/{file}:{line} ({w}): {stmt}"))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "log statements must never contain key presses:\n{}",
        offenders.join("\n")
    );
}
