//! Entfernt Markdown-Zeichen, damit sie beim Vorlesen nicht mitgesprochen werden
//! (z. B. „Sternchen Sternchen“ bei **fettem** Text).
//!
//! Die Regeln sind bewusst vorsichtig: Normaler Text ohne Markdown bleibt unverändert,
//! und Zeichen wie `*` in „3 * 4“ oder `_` in „snake_case“ bleiben erhalten.

/// Wandelt Markdown in reinen Text zum Vorlesen um.
pub fn strip_markdown(text: &str) -> String {
    let mut lines = Vec::new();
    let mut in_code_block = false;
    for line in text.lines() {
        let trimmed = line.trim();
        // Zeilen mit ``` oder ~~~ öffnen bzw. schließen Codeblöcke; der Code selbst wird gelesen.
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block {
            lines.push(line.to_string());
            continue;
        }
        if is_rule(trimmed) || is_table_separator(trimmed) {
            continue;
        }
        lines.push(strip_line(trimmed));
    }
    lines.join("\n")
}

/// Trennlinien wie `---`, `***` oder `___`.
fn is_rule(line: &str) -> bool {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3 && matches!(chars[0], '-' | '*' | '_') && chars.iter().all(|&c| c == chars[0])
}

/// Trennzeile unter einem Tabellenkopf, z. B. `|---|:---:|`.
fn is_table_separator(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// Entfernt Zeilenpräfixe (Überschrift, Zitat, Aufzählung, Tabelle) und Inline-Markdown.
fn strip_line(line: &str) -> String {
    let mut line = line;
    // Zitate, auch verschachtelt („> > Text“).
    while let Some(rest) = line.strip_prefix('>') {
        line = rest.trim_start();
    }

    let mut is_heading = false;
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        line = line[hashes..].trim_start();
        line = line.trim_end_matches('#').trim_end();
        is_heading = true;
    }

    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            line = rest.trim_start();
            break;
        }
    }
    // Aufgabenlisten: „[ ] “ bzw. „[x] “.
    for marker in ["[ ] ", "[x] ", "[X] "] {
        if let Some(rest) = line.strip_prefix(marker) {
            line = rest;
            break;
        }
    }

    let mut out = if line.starts_with('|') {
        // Tabellenzeile: Zellen mit Komma trennen.
        line.trim_matches('|')
            .split('|')
            .map(|cell| strip_inline(cell.trim()))
            .filter(|cell| !cell.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        strip_inline(line)
    };

    // Überschriften enden mit einem Punkt, damit danach eine Pause kommt.
    if is_heading && !out.is_empty() && !out.ends_with(['.', '!', '?', ':']) {
        out.push('.');
    }
    out
}

/// Entfernt Hervorhebungen (`**`, `*`, `__`, `_`, `~~`), Code-Backticks und Link-Syntax.
fn strip_inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() && is_markdown_char(chars[i + 1]) => {
                // Maskiertes Zeichen („\*“) bleibt als Zeichen stehen.
                out.push(chars[i + 1]);
                i += 2;
            }
            '!' if chars.get(i + 1) == Some(&'[') => {
                // Bild: ![Beschreibung](url) → Beschreibung
                match parse_link(&chars, i + 1) {
                    Some((label, end)) => {
                        out.push_str(&strip_inline(&label));
                        i = end;
                    }
                    None => {
                        out.push(c);
                        i += 1;
                    }
                }
            }
            '[' => match parse_link(&chars, i) {
                Some((label, end)) => {
                    out.push_str(&strip_inline(&label));
                    i = end;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            '`' => {
                // Backticks fallen weg, der Code dazwischen bleibt.
                i += 1;
            }
            '*' | '_' | '~' => {
                let run = chars[i..].iter().take_while(|&&x| x == c).count();
                let before = i.checked_sub(1).map(|j| chars[j]);
                let after = chars.get(i + run).copied();
                let space_before = before.map_or(true, char::is_whitespace);
                let space_after = after.map_or(true, char::is_whitespace);
                let is_delimiter = match c {
                    // „3 * 4“: frei stehende Sternchen bleiben.
                    '*' => !(space_before && space_after),
                    // „snake_case“: Unterstriche mitten im Wort bleiben.
                    '_' => {
                        let inside_word = before.is_some_and(char::is_alphanumeric)
                            && after.is_some_and(char::is_alphanumeric);
                        !inside_word && !(space_before && space_after)
                    }
                    // Nur „~~“ ist Durchstreichen; eine einzelne Tilde („~5 min“) bleibt.
                    _ => run >= 2 && !(space_before && space_after),
                };
                if !is_delimiter {
                    out.extend(std::iter::repeat(c).take(run));
                }
                i += run;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn is_markdown_char(c: char) -> bool {
    matches!(c, '*' | '_' | '`' | '~' | '[' | ']' | '#' | '\\' | '|' | '>' | '!')
}

/// Liest `[Text](url)` ab `start` (der Position von `[`). Gibt den Text und die Position
/// nach der schließenden Klammer zurück.
fn parse_link(chars: &[char], start: usize) -> Option<(String, usize)> {
    let close = start + 1 + chars[start + 1..].iter().position(|&c| c == ']')?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = close + 2 + chars[close + 2..].iter().position(|&c| c == ')')?;
    Some((chars[start + 1..close].iter().collect(), end + 1))
}

#[cfg(test)]
mod tests {
    use super::strip_markdown;

    #[test]
    fn removes_emphasis() {
        assert_eq!(strip_markdown("Das ist **wichtig** und *kursiv*."), "Das ist wichtig und kursiv.");
        assert_eq!(strip_markdown("__fett__ und _schräg_ und ***beides***"), "fett und schräg und beides");
        assert_eq!(strip_markdown("~~alt~~ neu"), "alt neu");
    }

    #[test]
    fn keeps_plain_symbols() {
        assert_eq!(strip_markdown("3 * 4 = 12"), "3 * 4 = 12");
        assert_eq!(strip_markdown("Die Variable snake_case_name"), "Die Variable snake_case_name");
        assert_eq!(strip_markdown("Dauer ~5 Minuten"), "Dauer ~5 Minuten");
        assert_eq!(strip_markdown("Ganz normaler Text."), "Ganz normaler Text.");
    }

    #[test]
    fn removes_headings_lists_and_quotes() {
        let text = "# Titel\n\n## Abschnitt eins\n- Punkt **eins**\n* Punkt zwei\n> Zitat\n- [x] Erledigt";
        assert_eq!(
            strip_markdown(text),
            "Titel.\n\nAbschnitt eins.\nPunkt eins\nPunkt zwei\nZitat\nErledigt"
        );
    }

    #[test]
    fn removes_links_code_and_rules() {
        let text = "Siehe [die Doku](https://example.com) und `cargo build`.\n---\n![Logo](logo.png)";
        assert_eq!(strip_markdown(text), "Siehe die Doku und cargo build.\nLogo");
        assert_eq!(strip_markdown("```rust\nlet x = 1;\n```"), "let x = 1;");
    }

    #[test]
    fn reads_tables_as_lists() {
        let text = "| Name | Wert |\n|---|:---:|\n| **A** | 1 |";
        assert_eq!(strip_markdown(text), "Name, Wert\nA, 1");
    }

    #[test]
    fn escaped_characters_stay() {
        assert_eq!(strip_markdown(r"Ein \*Sternchen\*"), "Ein *Sternchen*");
    }
}
