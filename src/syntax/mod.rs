use syntect::highlighting::ThemeSet;
use syntect::html::highlighted_html_for_string;
use syntect::parsing::SyntaxSet;
use std::sync::LazyLock;

#[allow(dead_code)]
static SYNTAX_SET: LazyLock<SyntaxSet> = LazyLock::new(|| {
    SyntaxSet::load_defaults_newlines()
});

#[allow(dead_code)]
static THEME_SET: LazyLock<ThemeSet> = LazyLock::new(|| {
    ThemeSet::load_defaults()
});

#[allow(dead_code)]
pub struct SyntaxHighlighter;

#[allow(dead_code)]
impl SyntaxHighlighter {
    pub fn new() -> Self {
        Self
    }

    pub fn highlight(&self, code: &str, lang: &str) -> String {
        let syntax = SYNTAX_SET
            .find_syntax_by_token(lang)
            .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());

        let theme = &THEME_SET.themes["base16-ocean.dark"];

        match highlighted_html_for_string(code, &SYNTAX_SET, syntax, theme) {
            Ok(html) => html,
            Err(_) => code.to_string(),
        }
    }

    pub fn highlight_lines(&self, code: &str, lang: &str, start_line: usize, end_line: usize) -> String {
        let lines: Vec<&str> = code.lines().collect();
        let selected: Vec<&str> = lines.iter()
            .skip(start_line)
            .take(end_line - start_line + 1)
            .copied()
            .collect();
        self.highlight(&selected.join("\n"), lang)
    }

    pub fn detect_language(&self, filename: &str) -> &str {
        SYNTAX_SET
            .find_syntax_for_file(filename)
            .ok()
            .flatten()
            .map(|s| s.name.as_str())
            .unwrap_or("Plain Text")
    }

    pub fn guess_language_from_content(&self, content: &str) -> &str {
        if let Some(syntax) = SYNTAX_SET.find_syntax_by_first_line(content) {
            return &syntax.name;
        }

        for (pattern, lang) in LANGUAGE_PATTERNS {
            if content.contains(pattern) {
                return lang;
            }
        }

        "Plain Text"
    }

    pub fn available_themes(&self) -> Vec<String> {
        THEME_SET.themes.keys().cloned().collect()
    }

    pub fn has_syntax(&self, lang: &str) -> bool {
        SYNTAX_SET.find_syntax_by_token(lang).is_some()
    }
}

#[allow(dead_code)]
const LANGUAGE_PATTERNS: &[(&str, &str)] = &[
    ("fn ", "Rust"),
    ("use std::", "Rust"),
    ("impl ", "Rust"),
    ("#![", "Rust"),
    ("def ", "Python"),
    ("import ", "Python"),
    ("from ", "Python"),
    ("function ", "JavaScript"),
    ("const ", "JavaScript"),
    ("let ", "JavaScript"),
    ("console.", "JavaScript"),
    ("export ", "TypeScript"),
    ("interface ", "TypeScript"),
    ("type ", "TypeScript"),
    ("func ", "Go"),
    ("package ", "Go"),
    ("fmt.", "Go"),
    ("require(", "Go"),
    ("puts ", "Ruby"),
    ("def ", "Ruby"),
    ("class ", "Java"),
    ("public static", "Java"),
    ("System.out", "Java"),
    ("#include", "C"),
    ("int main", "C"),
    ("printf", "C"),
];
