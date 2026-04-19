use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    Url,
    Json,
    Code,
    Text,
}

impl ContentType {
    pub fn detect(content: &str) -> Self {
        let trimmed = content.trim();

        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return Self::Url;
        }

        if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
            return Self::Json;
        }

        let code_indicators = [
            "fn ", "def ", "function ", "class ", "=> ", "-> ", "pub ", "impl ",
            "import ", "from ", "const ", "let ", "var ", "return ", "if (",
            "for (", "while (", "struct ", "enum ", "trait ", "interface ",
            "package ", "module ", "#include", "#define", "async ", "await ",
        ];
        if code_indicators.iter().any(|ind| trimmed.contains(ind)) {
            return Self::Code;
        }

        // Check for common code patterns with braces/brackets
        let has_braces = trimmed.contains('{') && trimmed.contains('}');
        let has_semicolons = trimmed.matches(';').count() >= 2;
        if has_braces && has_semicolons {
            return Self::Code;
        }

        Self::Text
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Json => "json",
            Self::Code => "code",
            Self::Text => "text",
        }
    }
}

impl std::fmt::Display for ContentType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_url() {
        assert_eq!(ContentType::detect("https://example.com"), ContentType::Url);
        assert_eq!(ContentType::detect("http://foo.bar/baz"), ContentType::Url);
        assert_eq!(ContentType::detect("  https://trimmed.com  "), ContentType::Url);
    }

    #[test]
    fn detect_json() {
        assert_eq!(ContentType::detect(r#"{"key": "value"}"#), ContentType::Json);
        assert_eq!(ContentType::detect("[1, 2, 3]"), ContentType::Json);
        assert_eq!(ContentType::detect(r#"{"nested": {"a": 1}}"#), ContentType::Json);
    }

    #[test]
    fn detect_code() {
        assert_eq!(ContentType::detect("fn main() {}"), ContentType::Code);
        assert_eq!(ContentType::detect("def hello():"), ContentType::Code);
        assert_eq!(ContentType::detect("function foo() { return 1; }"), ContentType::Code);
        assert_eq!(ContentType::detect("class Foo { bar; baz; }"), ContentType::Code);
    }

    #[test]
    fn detect_text() {
        assert_eq!(ContentType::detect("hello world"), ContentType::Text);
        assert_eq!(ContentType::detect("some random notes"), ContentType::Text);
    }
}
