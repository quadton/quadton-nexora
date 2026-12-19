use std::collections::BTreeMap;

use crate::error::{NexoraError, Result};

/// Minimal Valve KeyValues parser used for Steam's local manifests and library index.
/// It reads data only and never evaluates anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    String(String),
    Object(BTreeMap<String, VdfValue>),
}

impl VdfValue {
    pub fn as_object(&self) -> Option<&BTreeMap<String, VdfValue>> {
        match self {
            Self::Object(map) => Some(map),
            Self::String(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            Self::Object(_) => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&VdfValue> {
        let map = self.as_object()?;
        map.get(key)
            .or_else(|| map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v))
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(VdfValue::as_str)
    }

    pub fn get_object(&self, key: &str) -> Option<&BTreeMap<String, VdfValue>> {
        self.get(key).and_then(VdfValue::as_object)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    LBrace,
    RBrace,
    Str(String),
}

fn tokenize(text: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() => {
                chars.next();
            }
            '/' => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    for next in chars.by_ref() {
                        if next == '\n' {
                            break;
                        }
                    }
                } else {
                    return Err(NexoraError::Adapter("unexpected '/' in VDF data".into()));
                }
            }
            '{' => {
                chars.next();
                tokens.push(Token::LBrace);
            }
            '}' => {
                chars.next();
                tokens.push(Token::RBrace);
            }
            '"' => {
                chars.next();
                let mut value = String::new();
                let mut closed = false;
                while let Some(ch) = chars.next() {
                    match ch {
                        '\\' => match chars.next() {
                            Some('n') => value.push('\n'),
                            Some('t') => value.push('\t'),
                            Some('\\') => value.push('\\'),
                            Some('"') => value.push('"'),
                            Some(other) => {
                                value.push('\\');
                                value.push(other);
                            }
                            None => break,
                        },
                        '"' => {
                            closed = true;
                            break;
                        }
                        other => value.push(other),
                    }
                }
                if !closed {
                    return Err(NexoraError::Adapter("unterminated string in VDF data".into()));
                }
                tokens.push(Token::Str(value));
            }
            _ => {
                let mut value = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch.is_whitespace() || ch == '{' || ch == '}' || ch == '"' {
                        break;
                    }
                    value.push(ch);
                    chars.next();
                }
                tokens.push(Token::Str(value));
            }
        }
    }
    Ok(tokens)
}

fn parse_object(tokens: &[Token], cursor: &mut usize, nested: bool) -> Result<BTreeMap<String, VdfValue>> {
    let mut map = BTreeMap::new();
    while *cursor < tokens.len() {
        match &tokens[*cursor] {
            Token::RBrace => {
                if !nested {
                    return Err(NexoraError::Adapter("unexpected closing brace in VDF data".into()));
                }
                *cursor += 1;
                return Ok(map);
            }
            Token::LBrace => {
                return Err(NexoraError::Adapter("unexpected opening brace in VDF data".into()));
            }
            Token::Str(key) => {
                let key = key.clone();
                *cursor += 1;
                match tokens.get(*cursor) {
                    Some(Token::LBrace) => {
                        *cursor += 1;
                        let child = parse_object(tokens, cursor, true)?;
                        map.insert(key, VdfValue::Object(child));
                    }
                    Some(Token::Str(value)) => {
                        map.insert(key, VdfValue::String(value.clone()));
                        *cursor += 1;
                    }
                    Some(Token::RBrace) => {
                        return Err(NexoraError::Adapter(format!("missing value for VDF key '{key}'")));
                    }
                    None => {
                        return Err(NexoraError::Adapter(format!("missing value for VDF key '{key}'")));
                    }
                }
            }
        }
    }
    if nested {
        return Err(NexoraError::Adapter("unterminated object in VDF data".into()));
    }
    Ok(map)
}

pub fn parse(text: &str) -> Result<VdfValue> {
    let tokens = tokenize(text)?;
    let mut cursor = 0;
    let map = parse_object(&tokens, &mut cursor, false)?;
    Ok(VdfValue::Object(map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_appmanifest_shape() {
        let text = r#"
            "AppState"
            {
                "appid"      "440"
                "name"       "Team Fortress 2"
                "installdir" "Team Fortress 2"
                "UserConfig" { "language" "english" }
            }
        "#;
        let parsed = parse(text).unwrap();
        let state = parsed.get("AppState").unwrap();
        assert_eq!(state.get_str("appid"), Some("440"));
        assert_eq!(state.get_str("name"), Some("Team Fortress 2"));
        assert_eq!(state.get("UserConfig").unwrap().get_str("language"), Some("english"));
    }

    #[test]
    fn rejects_unterminated_manifest() {
        assert!(parse("\"AppState\" { \"appid\" \"1\"").is_err());
    }
}
