use slint::StyledText;
use std::fmt::Write;

pub fn styled(output: &str, light: bool) -> StyledText {
    let mut markup = String::with_capacity(output.len().saturating_mul(2));
    for (index, line) in output.lines().enumerate() {
        if index > 0 {
            markup.push_str("  \n");
        }
        let accent = severity(line, light);
        if let Some(color) = accent {
            let _ = write!(markup, "<font color=\"{color}\">");
        }
        if line.is_empty() {
            markup.push_str("&#160;");
        }
        for character in line.chars() {
            match character {
                '\t' => markup.push_str("&#160;&#160;&#160;&#160;"),
                ' ' => markup.push_str("&#160;"),
                character if character.is_ascii_punctuation() => {
                    let _ = write!(markup, "&#{};", character as u32);
                }
                character => markup.push(character),
            }
        }
        if accent.is_some() {
            markup.push_str("</font>");
        }
    }
    StyledText::from_markdown(&markup).unwrap_or_else(|_| StyledText::from_plain_text(output))
}

fn severity(line: &str, light: bool) -> Option<&'static str> {
    let lower = line.to_ascii_lowercase();
    let contains = |words: &[&str]| {
        lower
            .split(|character: char| !character.is_ascii_alphanumeric())
            .any(|word| words.contains(&word))
    };
    if contains(&[
        "error",
        "err",
        "failed",
        "fatal",
        "exception",
        "panic",
        "panicked",
        "traceback",
    ]) {
        Some(if light { "#b62541" } else { "#ff6378" })
    } else if contains(&["warn", "warning", "starting", "waiting"]) {
        Some(if light { "#875600" } else { "#ffd743" })
    } else if contains(&["ready", "listening", "started", "successfully"]) {
        Some(if light { "#087748" } else { "#40e586" })
    } else if contains(&["info"])
        || ["GET ", "POST ", "PUT ", "PATCH ", "DELETE "]
            .iter()
            .any(|verb| line.trim_start().starts_with(verb))
    {
        Some(if light { "#115eaa" } else { "#55adff" })
    } else {
        None
    }
}
