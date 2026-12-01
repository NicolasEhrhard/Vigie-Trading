//! Applies a `D` message of the real time channel to the previous answer.

use crate::error::AppError;

pub fn apply_delta(previous: &str, delta: &str) -> Result<String, AppError> {
    // Positions count Unicode characters, not bytes.
    let characters: Vec<char> = previous.chars().collect();
    let mut position = 0usize;
    let mut result = String::new();
    for piece in delta.split('\t') {
        let mut rest = piece.chars();
        match rest.next() {
            None => {}
            Some('+') => {
                let spaced = piece.replace('+', " ");
                let decoded = urlencoding::decode(&spaced).map_err(|_| invalid(piece))?;
                result.push_str(decoded.trim());
            }
            Some(sign @ ('=' | '-')) => {
                let count: usize = rest.as_str().trim().parse().map_err(|_| invalid(piece))?;
                let end = position
                    .checked_add(count)
                    .filter(|end| *end <= characters.len())
                    .ok_or_else(|| invalid(piece))?;
                if sign == '=' {
                    result.extend(&characters[position..end]);
                }
                position = end;
            }
            Some(_) => return Err(invalid(piece)),
        }
    }
    Ok(result)
}

fn invalid(piece: &str) -> AppError {
    let excerpt: String = piece.chars().take(80).collect();
    AppError::Invalid(format!("invalid delta piece: {excerpt}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_one_value() {
        let result = apply_delta(r#"{"a":1,"b":2}"#, "=5\t-1\t+3\t=7").unwrap();
        assert_eq!(result, r#"{"a":3,"b":2}"#);
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(apply_delta("x", "=1\t+%22y%22").unwrap(), r#"x"y""#);
    }

    #[test]
    fn turns_plus_signs_into_spaces_and_trims() {
        assert_eq!(apply_delta("", "+a+b").unwrap(), "a b");
    }

    #[test]
    fn counts_unicode_characters() {
        assert_eq!(apply_delta("é1", "=1\t-1\t+2").unwrap(), "é2");
    }

    #[test]
    fn rejects_a_position_beyond_the_previous_answer() {
        assert!(apply_delta("ab", "=3").is_err());
        assert!(apply_delta("ab", "?1").is_err());
    }
}
