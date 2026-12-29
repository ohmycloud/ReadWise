//! Fast, theme-adaptive syntax highlighter & heuristic language detector for Reader code blocks.
//!
//! Handles explicit HTML `language-*` classes AND language-less `<pre><code>` blocks from EPUB/PDF
//! books (including Zig, Rust, C/C++, Go, Python, JS/TS, Java/Kotlin/Swift, SQL, Shell, JSON,
//! YAML/TOML, HTML/CSS). Colors adapt cleanly to both light paper and dark inkstone themes.

use nsh_core::prelude::*;

use crate::palette::hex_to_hsla;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Comment,
    Keyword,
    Type,
    String,
    Number,
    Function,
    Constant,
    Operator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeToken {
    pub kind: TokenKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeLang {
    Zig,
    Rust,
    CStyle, // C, C++, Java, Kotlin, Swift, C#, Go, JS, TS
    Python,
    Shell,
    Sql,
    Json,
    Html,
    Css,
    YamlToml,
    Generic,
}

impl CodeLang {
    pub fn display_badge(self, raw_hint: Option<&str>) -> Option<&'static str> {
        if let Some(hint) = raw_hint {
            let norm = normalize_lang_name(hint);
            if !norm.is_empty() {
                return Some(match norm.as_str() {
                    "zig" => "ZIG",
                    "rust" | "rs" => "RUST",
                    "c" => "C",
                    "cpp" | "c++" | "cxx" | "cc" | "hpp" => "C++",
                    "go" | "golang" => "GO",
                    "python" | "py" => "PYTHON",
                    "javascript" | "js" | "mjs" | "cjs" => "JS",
                    "typescript" | "ts" => "TS",
                    "tsx" => "TSX",
                    "jsx" => "JSX",
                    "java" => "JAVA",
                    "kotlin" | "kt" => "KOTLIN",
                    "swift" => "SWIFT",
                    "csharp" | "cs" | "c#" => "C#",
                    "sql" | "sqlite" | "postgres" => "SQL",
                    "sh" | "bash" | "zsh" | "shell" | "console" => "SHELL",
                    "json" | "jsonc" => "JSON",
                    "yaml" | "yml" => "YAML",
                    "toml" => "TOML",
                    "html" | "xml" | "svg" => "HTML",
                    "css" | "scss" => "CSS",
                    "ruby" | "rb" => "RUBY",
                    "lua" => "LUA",
                    _ => return self.default_badge(),
                });
            }
        }
        self.default_badge()
    }

    fn default_badge(self) -> Option<&'static str> {
        match self {
            Self::Zig => Some("ZIG"),
            Self::Rust => Some("RUST"),
            Self::Python => Some("PYTHON"),
            Self::Sql => Some("SQL"),
            Self::Json => Some("JSON"),
            Self::Html => Some("HTML"),
            Self::Css => Some("CSS"),
            Self::Shell => Some("SHELL"),
            Self::YamlToml => Some("CONFIG"),
            Self::CStyle | Self::Generic => None,
        }
    }

    fn uses_hash_comments(self) -> bool {
        matches!(self, Self::Python | Self::Shell | Self::YamlToml)
    }

    fn uses_slash_comments(self) -> bool {
        matches!(
            self,
            Self::Zig | Self::Rust | Self::CStyle | Self::Css | Self::Json | Self::Generic
        )
    }

    fn uses_dash_comments(self) -> bool {
        matches!(self, Self::Sql)
    }
}

/// Theme-adaptive editorial syntax colors (Allsum / Catppuccin / GitHub-inspired paper tones).
pub fn token_color(kind: TokenKind, dark: bool, fallback_text: Hsla) -> Hsla {
    match (kind, dark) {
        (TokenKind::Plain, _) => fallback_text,
        // Warm inkstone/sage italic comments
        (TokenKind::Comment, false) => hex_to_hsla("#7A766E"),
        (TokenKind::Comment, true) => hex_to_hsla("#828996"),
        // Refined plum-violet keywords (`fn`, `var`, `return`, `if`, `pub`, `def`)
        (TokenKind::Keyword, false) => hex_to_hsla("#863B8C"),
        (TokenKind::Keyword, true) => hex_to_hsla("#C99CE8"),
        // Deep jade/teal types (`i32`, `usize`, `String`, `Vec`, `Option`)
        (TokenKind::Type, false) => hex_to_hsla("#1A7078"),
        (TokenKind::Type, true) => hex_to_hsla("#6AC9CE"),
        // Forest olive strings
        (TokenKind::String, false) => hex_to_hsla("#287038"),
        (TokenKind::String, true) => hex_to_hsla("#98CE82"),
        // Warm terracotta / burnt-sienna numbers
        (TokenKind::Number, false) => hex_to_hsla("#B04B14"),
        (TokenKind::Number, true) => hex_to_hsla("#E8A86E"),
        // Editorial sapphire function names, macros & builtins (`badPointer`, `@import`, `println!`)
        (TokenKind::Function, false) => hex_to_hsla("#1E56A0"),
        (TokenKind::Function, true) => hex_to_hsla("#7CB4F8"),
        // Ochre constants (`true`, `false`, `null`, `self`, `None`)
        (TokenKind::Constant, false) => hex_to_hsla("#9A5B13"),
        (TokenKind::Constant, true) => hex_to_hsla("#E6C07B"),
        // Subtle operators & punctuation
        (TokenKind::Operator, false) => hex_to_hsla("#635D55"),
        (TokenKind::Operator, true) => hex_to_hsla("#9DA5B4"),
    }
}

pub fn normalize_lang_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("language-")
        .or_else(|| lower.strip_prefix("lang-"))
        .or_else(|| lower.strip_prefix("brush:"))
        .unwrap_or(&lower)
        .trim();
    stripped
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .next()
        .unwrap_or("")
        .to_string()
}

/// Extract optional language hint from a `<pre ...><code ...>` HTML snippet.
pub fn extract_code_language(html: &str) -> Option<String> {
    // Inspect the opening `<pre ...>` and optional `<code ...>` tags only.
    let mut rest = html.trim();
    for _ in 0..3 {
        if !rest.starts_with('<') {
            break;
        }
        let gt = rest.find('>')?;
        let tag = &rest[..=gt];
        if let Some(lang) = extract_lang_from_tag(tag) {
            return Some(lang);
        }
        rest = rest[gt + 1..].trim_start();
    }
    None
}

fn extract_lang_from_tag(tag: &str) -> Option<String> {
    for attr in ["data-lang", "data-language", "lang", "class"] {
        if let Some(val) = extract_attr_value(tag, attr) {
            for token in val.split_whitespace() {
                let low = token.to_ascii_lowercase();
                if let Some(l) = low
                    .strip_prefix("language-")
                    .or_else(|| low.strip_prefix("lang-"))
                {
                    let norm = normalize_lang_name(l);
                    if !norm.is_empty() && norm != "plain" && norm != "text" {
                        return Some(norm);
                    }
                } else if attr != "class" {
                    let norm = normalize_lang_name(&low);
                    if !norm.is_empty() {
                        return Some(norm);
                    }
                } else if is_known_bare_lang(&low) {
                    return Some(low);
                }
            }
        }
    }
    None
}

fn is_known_bare_lang(tok: &str) -> bool {
    matches!(
        tok,
        "zig"
            | "rust"
            | "rs"
            | "c"
            | "cpp"
            | "go"
            | "golang"
            | "python"
            | "py"
            | "js"
            | "javascript"
            | "ts"
            | "typescript"
            | "tsx"
            | "jsx"
            | "java"
            | "kotlin"
            | "swift"
            | "sql"
            | "bash"
            | "sh"
            | "zsh"
            | "shell"
            | "json"
            | "yaml"
            | "yml"
            | "toml"
            | "html"
            | "xml"
            | "css"
            | "ruby"
            | "lua"
    )
}

fn extract_attr_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower.find(&needle)?;
    let after = &tag[pos + needle.len()..];
    let first = after.as_bytes().first().copied()?;
    if first == b'"' || first == b'\'' {
        let quote = first as char;
        let rest = &after[1..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_string())
    } else {
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .unwrap_or(after.len());
        Some(after[..end].to_string())
    }
}

/// Detect the programming language from an optional hint or code heuristics.
pub fn detect_language(code: &str, hint: Option<&str>) -> CodeLang {
    if let Some(h) = hint {
        match normalize_lang_name(h).as_str() {
            "zig" => return CodeLang::Zig,
            "rust" | "rs" => return CodeLang::Rust,
            "python" | "py" | "ruby" | "rb" => return CodeLang::Python,
            "sh" | "bash" | "zsh" | "shell" | "console" => return CodeLang::Shell,
            "sql" | "sqlite" | "postgres" => return CodeLang::Sql,
            "json" | "jsonc" => return CodeLang::Json,
            "html" | "xml" | "svg" => return CodeLang::Html,
            "css" | "scss" => return CodeLang::Css,
            "yaml" | "yml" | "toml" => return CodeLang::YamlToml,
            "c" | "cpp" | "c++" | "cxx" | "cc" | "go" | "golang" | "js" | "javascript" | "ts"
            | "typescript" | "tsx" | "jsx" | "java" | "kotlin" | "kt" | "swift" | "cs"
            | "csharp" => return CodeLang::CStyle,
            _ => {}
        }
    }

    let trimmed = code.trim();
    if trimmed.is_empty() {
        return CodeLang::Generic;
    }

    // JSON check
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if trimmed.contains("\":") && !trimmed.contains("fn ") && !trimmed.contains("function ") {
            return CodeLang::Json;
        }
    }

    // HTML / XML check
    if trimmed.starts_with('<') && (trimmed.contains("</") || trimmed.contains("/>")) {
        return CodeLang::Html;
    }

    // Zig heuristics: `@import`, `comptime`, `errdefer`, `orelse`, `fn ... *i32` / `var x: i32`, `std.debug`
    if trimmed.contains("@import(")
        || trimmed.contains("comptime ")
        || trimmed.contains("errdefer ")
        || trimmed.contains("orelse ")
        || trimmed.contains("std.debug.")
        || (trimmed.contains("fn ") && trimmed.contains("var ") && trimmed.contains('{'))
    {
        return CodeLang::Zig;
    }

    // Rust heuristics
    if trimmed.contains("let mut ")
        || trimmed.contains("impl ")
        || trimmed.contains("println!(")
        || trimmed.contains("format!(")
        || trimmed.contains("#[derive")
        || (trimmed.contains("fn ") && trimmed.contains("->"))
    {
        return CodeLang::Rust;
    }

    // SQL heuristics
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("SELECT ")
        || upper.starts_with("CREATE TABLE")
        || upper.starts_with("INSERT INTO")
        || upper.starts_with("UPDATE ")
        || (upper.contains("SELECT ") && upper.contains(" FROM "))
    {
        return CodeLang::Sql;
    }

    // Python heuristics
    if trimmed.contains("def ")
        || trimmed.contains("elif ")
        || trimmed.contains("if __name__")
        || (trimmed.contains("import ") && !trimmed.contains(';'))
    {
        return CodeLang::Python;
    }

    // Shell heuristics
    if trimmed.starts_with("#!/")
        || trimmed.starts_with("$ ")
        || trimmed.contains("cargo ")
        || trimmed.contains("brew install")
    {
        return CodeLang::Shell;
    }

    CodeLang::CStyle
}

/// Tokenize source code into merged syntax spans for crisp native rendering.
pub fn highlight_code(code: &str, hint: Option<&str>) -> (CodeLang, Vec<CodeToken>) {
    let lang = detect_language(code, hint);
    let tokens = highlight_code_with_lang(code, lang);
    (lang, tokens)
}

/// Tokenize source code using a pre-detected `CodeLang` (keeps syntax highlighting consistent
/// across paginated chunks of a multi-page code listing).
pub fn highlight_code_with_lang(code: &str, lang: CodeLang) -> Vec<CodeToken> {
    let mut tokens: Vec<CodeToken> = Vec::with_capacity(code.len() / 5 + 8);
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    let push = |out: &mut Vec<CodeToken>, kind: TokenKind, slice: &str| {
        if slice.is_empty() {
            return;
        }
        if let Some(last) = out.last_mut()
            && last.kind == kind
        {
            last.text.push_str(slice);
            return;
        }
        out.push(CodeToken {
            kind,
            text: slice.to_string(),
        });
    };

    while i < len {
        let b = bytes[i];

        // Whitespace (preserve exact layout/newlines)
        if b.is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            push(&mut tokens, TokenKind::Plain, &code[start..i]);
            continue;
        }

        // Line comments: `// ...`
        if lang.uses_slash_comments() && i + 1 < len && b == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            push(&mut tokens, TokenKind::Comment, &code[start..i]);
            continue;
        }

        // Block comments: `/* ... */`
        if lang.uses_slash_comments() && i + 1 < len && b == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            push(&mut tokens, TokenKind::Comment, &code[start..i]);
            continue;
        }

        // Hash comments (`# ...`) in Python / Shell / YAML / TOML
        if lang.uses_hash_comments() && b == b'#' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            push(&mut tokens, TokenKind::Comment, &code[start..i]);
            continue;
        }

        // SQL comments (`-- ...`)
        if lang.uses_dash_comments() && i + 1 < len && b == b'-' && bytes[i + 1] == b'-' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            push(&mut tokens, TokenKind::Comment, &code[start..i]);
            continue;
        }

        // HTML comments (`<!-- ... -->`)
        if lang == CodeLang::Html && code[i..].starts_with("<!--") {
            let start = i;
            i = code[i + 4..]
                .find("-->")
                .map(|p| i + 4 + p + 3)
                .unwrap_or(len);
            push(&mut tokens, TokenKind::Comment, &code[start..i]);
            continue;
        }

        // C/C++ preprocessor (`#include`, `#define`) or Rust attributes (`#[...]`)
        if b == b'#' && !lang.uses_hash_comments() {
            let start = i;
            if i + 1 < len && bytes[i + 1] == b'[' {
                let mut depth = 0usize;
                while i < len {
                    if bytes[i] == b'[' {
                        depth += 1;
                    } else if bytes[i] == b']' {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    i += 1;
                }
                push(&mut tokens, TokenKind::Function, &code[start..i]);
                continue;
            } else {
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                push(&mut tokens, TokenKind::Keyword, &code[start..i]);
                continue;
            }
        }

        // Zig builtins (`@import`, `@as`, `@intCast`) & Python/Java decorators (`@override`)
        if b == b'@' && i + 1 < len && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            push(&mut tokens, TokenKind::Function, &code[start..i]);
            continue;
        }

        // Quoted strings: `"..."`, `'...'`, `` `...` ``
        if b == b'"' || b == b'`' || (b == b'\'' && !is_rust_lifetime(lang, bytes, i)) {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' && quote != b'`' {
                    break;
                }
                i += 1;
            }
            push(&mut tokens, TokenKind::String, &code[start..i]);
            continue;
        }

        // Numbers (`10`, `0xFF`, `3.14`, `1_000u32`, `0b1010`)
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || (bytes[i] == b'.'
                        && i + 1 < len
                        && bytes[i + 1].is_ascii_digit()))
            {
                i += 1;
            }
            push(&mut tokens, TokenKind::Number, &code[start..i]);
            continue;
        }

        // Identifiers, keywords, types, constants, and function calls
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            // Include Rust macro `!` suffix
            let is_macro = lang == CodeLang::Rust && i < len && bytes[i] == b'!';
            if is_macro {
                i += 1;
            }
            let word = &code[start..i];
            let next_non_ws = bytes[i..].iter().find(|c| !c.is_ascii_whitespace()).copied();

            let kind = if is_macro {
                TokenKind::Function
            } else if is_keyword(lang, word) {
                TokenKind::Keyword
            } else if is_constant(lang, word) {
                TokenKind::Constant
            } else if is_builtin_type(lang, word) {
                TokenKind::Type
            } else if next_non_ws == Some(b'(') {
                TokenKind::Function
            } else if is_upper_camel_type(word) {
                TokenKind::Type
            } else if is_all_caps_const(word) {
                TokenKind::Constant
            } else {
                TokenKind::Plain
            };
            push(&mut tokens, kind, word);
            continue;
        }

        // HTML tag brackets & attribute names
        if lang == CodeLang::Html && (b == b'<' || b == b'>' || b == b'/') {
            let start = i;
            i += 1;
            push(&mut tokens, TokenKind::Operator, &code[start..i]);
            continue;
        }

        // Single UTF-8 character fallback (operators, punctuation, non-ASCII text)
        let ch_len = code[i..].chars().next().map_or(1, char::len_utf8);
        let slice = &code[i..i + ch_len];
        let kind = if ch_len == 1
            && matches!(
                b,
                b'+' | b'-'
                    | b'*'
                    | b'/'
                    | b'%'
                    | b'='
                    | b'!'
                    | b'<'
                    | b'>'
                    | b'&'
                    | b'|'
                    | b'^'
                    | b'~'
                    | b'?'
                    | b':'
                    | b';'
                    | b','
                    | b'.'
                    | b'('
                    | b')'
                    | b'{'
                    | b'}'
                    | b'['
                    | b']'
            ) {
            TokenKind::Operator
        } else {
            TokenKind::Plain
        };
        push(&mut tokens, kind, slice);
        i += ch_len;
    }

    tokens
}

fn is_rust_lifetime(lang: CodeLang, bytes: &[u8], idx: usize) -> bool {
    if lang != CodeLang::Rust || idx + 1 >= bytes.len() {
        return false;
    }
    // `'a` followed by non-`'` (distinguishes lifetime `'a` from char literal `'a'`).
    let next = bytes[idx + 1];
    if !(next.is_ascii_alphabetic() || next == b'_') {
        return false;
    }
    let after = bytes.get(idx + 2).copied();
    after != Some(b'\'')
}

fn is_keyword(lang: CodeLang, w: &str) -> bool {
    if lang == CodeLang::Sql {
        return matches!(
            w.to_ascii_uppercase().as_str(),
            "SELECT"
                | "FROM"
                | "WHERE"
                | "INSERT"
                | "INTO"
                | "VALUES"
                | "UPDATE"
                | "SET"
                | "DELETE"
                | "CREATE"
                | "TABLE"
                | "INDEX"
                | "DROP"
                | "ALTER"
                | "JOIN"
                | "LEFT"
                | "RIGHT"
                | "INNER"
                | "OUTER"
                | "ON"
                | "AS"
                | "AND"
                | "OR"
                | "NOT"
                | "IN"
                | "IS"
                | "ORDER"
                | "BY"
                | "GROUP"
                | "HAVING"
                | "LIMIT"
                | "OFFSET"
                | "DISTINCT"
                | "PRIMARY"
                | "KEY"
                | "FOREIGN"
                | "REFERENCES"
                | "UNIQUE"
                | "DEFAULT"
                | "BEGIN"
                | "COMMIT"
                | "ROLLBACK"
                | "CASE"
                | "WHEN"
                | "THEN"
                | "ELSE"
                | "END"
        );
    }

    matches!(
        w,
        "fn" | "pub"
            | "var"
            | "const"
            | "let"
            | "mut"
            | "static"
            | "return"
            | "if"
            | "else"
            | "elif"
            | "while"
            | "for"
            | "loop"
            | "in"
            | "of"
            | "break"
            | "continue"
            | "switch"
            | "match"
            | "case"
            | "default"
            | "struct"
            | "enum"
            | "union"
            | "class"
            | "interface"
            | "trait"
            | "impl"
            | "type"
            | "typedef"
            | "where"
            | "use"
            | "mod"
            | "crate"
            | "super"
            | "extern"
            | "unsafe"
            | "async"
            | "await"
            | "move"
            | "ref"
            | "as"
            | "dyn"
            | "def"
            | "lambda"
            | "pass"
            | "yield"
            | "with"
            | "import"
            | "from"
            | "export"
            | "package"
            | "func"
            | "function"
            | "go"
            | "defer"
            | "errdefer"
            | "comptime"
            | "try"
            | "catch"
            | "orelse"
            | "throw"
            | "throws"
            | "finally"
            | "except"
            | "raise"
            | "new"
            | "delete"
            | "sizeof"
            | "typeof"
            | "inline"
            | "noinline"
            | "volatile"
            | "packed"
            | "align"
            | "error"
            | "test"
            | "and"
            | "or"
            | "not"
            | "is"
            | "public"
            | "private"
            | "protected"
            | "final"
            | "override"
            | "virtual"
            | "abstract"
            | "extends"
            | "implements"
            | "namespace"
            | "using"
            | "template"
            | "typename"
            | "auto"
            | "val"
            | "fun"
            | "when"
            | "object"
            | "select"
            | "chan"
            | "range"
            | "do"
            | "then"
            | "fi"
            | "esac"
            | "done"
            | "local"
            | "echo"
    )
}

fn is_constant(_lang: CodeLang, w: &str) -> bool {
    matches!(
        w,
        "true"
            | "false"
            | "True"
            | "False"
            | "null"
            | "NULL"
            | "nil"
            | "None"
            | "undefined"
            | "self"
            | "Self"
            | "this"
            | "NaN"
            | "Infinity"
    )
}

fn is_builtin_type(_lang: CodeLang, w: &str) -> bool {
    // Zig / Rust integer widths `i8..i128`, `u8..u128`, plus common primitives & stdlib types.
    if matches!(
        w,
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f16"
            | "f32"
            | "f64"
            | "f128"
            | "c_int"
            | "c_uint"
            | "c_char"
            | "bool"
            | "boolean"
            | "void"
            | "char"
            | "str"
            | "string"
            | "int"
            | "uint"
            | "long"
            | "short"
            | "float"
            | "double"
            | "byte"
            | "size_t"
            | "uint8_t"
            | "uint16_t"
            | "uint32_t"
            | "uint64_t"
            | "int32_t"
            | "int64_t"
            | "anyerror"
            | "anytype"
            | "anyopaque"
            | "noreturn"
            | "type"
            | "comptime_int"
            | "comptime_float"
            | "String"
            | "Vec"
            | "Option"
            | "Result"
            | "Box"
            | "Arc"
            | "Rc"
            | "HashMap"
            | "HashSet"
            | "BTreeMap"
            | "Path"
            | "PathBuf"
            | "Error"
            | "Promise"
            | "Array"
            | "Map"
            | "Set"
            | "number"
            | "any"
            | "unknown"
            | "never"
            | "INTEGER"
            | "TEXT"
            | "REAL"
            | "BLOB"
            | "VARCHAR"
    ) {
        return true;
    }
    false
}

fn is_upper_camel_type(w: &str) -> bool {
    let mut chars = w.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase() && chars.any(|c| c.is_ascii_lowercase())
}

fn is_all_caps_const(w: &str) -> bool {
    w.len() >= 2
        && w.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && w.chars().any(|c| c.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_zig_code_without_explicit_language_tag() {
        let zig = "fn badPointer() *i32 {\n    var x: i32 = 10;\n    return &x; // invalid: x goes out of scope\n}";
        let (lang, tokens) = highlight_code(zig, None);
        assert_eq!(lang, CodeLang::Zig);
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Keyword && t.text == "fn"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Function && t.text == "badPointer"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Type && t.text == "i32"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Keyword && t.text == "var"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Number && t.text == "10"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Keyword && t.text == "return"));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Comment && t.text.contains("goes out of scope")));
        // Round-trip preserves exact source text byte-for-byte
        let joined: String = tokens.into_iter().map(|t| t.text).collect();
        assert_eq!(joined, zig);
    }

    #[test]
    fn extracts_language_class_from_pre_and_code_tags() {
        assert_eq!(
            extract_code_language(r#"<pre class="language-rust"><code>fn main() {}</code></pre>"#),
            Some("rust".into())
        );
        assert_eq!(
            extract_code_language(r#"<pre><code class="sourceCode zig">var x = 1;</code></pre>"#),
            Some("zig".into())
        );
    }
}
