/// Parse a system locale string (e.g. "zh_CN.UTF-8") into a rust-i18n locale tag.
/// Returns None for "C", "POSIX", or empty/unparseable values.
fn parse_system_locale(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value == "C" || value == "POSIX" {
        return None;
    }

    // Strip encoding suffix: "zh_CN.UTF-8" -> "zh_CN"
    let without_encoding = value.split('.').next().unwrap_or(value);

    // Split language and region: "zh_CN" -> ("zh", "CN")
    if let Some((lang, region)) = without_encoding.split_once('_') {
        if region.is_empty() {
            Some(lang.to_string())
        } else {
            Some(format!("{lang}-{region}"))
        }
    } else {
        // Just a language code like "en"
        Some(without_encoding.to_string())
    }
}

/// Detect the locale to use, in priority order:
/// 1. cli_lang argument (from --lang)
/// 2. CLIPSTASH_LANG env var
/// 3. System LC_ALL / LANG env var (parsed)
/// 4. Fallback to "en"
pub fn detect_locale(cli_lang: Option<&str>) -> String {
    if let Some(lang) = cli_lang {
        if !lang.is_empty() {
            return lang.to_string();
        }
    }

    if let Ok(lang) = std::env::var("CLIPSTASH_LANG") {
        if !lang.is_empty() {
            return lang;
        }
    }

    for var in &["LC_ALL", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if let Some(locale) = parse_system_locale(&val) {
                return locale;
            }
        }
    }

    "en".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_zh_cn_utf8() {
        assert_eq!(parse_system_locale("zh_CN.UTF-8"), Some("zh-CN".into()));
    }

    #[test]
    fn parse_en_us_utf8() {
        assert_eq!(parse_system_locale("en_US.UTF-8"), Some("en-US".into()));
    }

    #[test]
    fn parse_c_locale() {
        assert_eq!(parse_system_locale("C"), None);
    }

    #[test]
    fn parse_posix_locale() {
        assert_eq!(parse_system_locale("POSIX"), None);
    }

    #[test]
    fn parse_bare_language_region() {
        assert_eq!(parse_system_locale("zh_CN"), Some("zh-CN".into()));
    }

    #[test]
    fn parse_just_lang() {
        assert_eq!(parse_system_locale("en"), Some("en".into()));
    }

    #[test]
    fn parse_empty() {
        assert_eq!(parse_system_locale(""), None);
    }

    #[test]
    fn cli_lang_takes_priority() {
        assert_eq!(detect_locale(Some("zh-CN")), "zh-CN");
    }

    #[test]
    fn detect_never_empty() {
        assert!(!detect_locale(None).is_empty());
    }
}
