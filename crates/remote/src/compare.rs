//! Whether a value of the state is what somebody waits for or expects.
use serde_json::Value;

/// A comparison of a value in the state with one that a person or an agent wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Equal,
    NotEqual,
    Less,
    AtMost,
    Greater,
    AtLeast,
    /// Equal to one of a list, such as `[won, lost]`.
    In,
    /// Something is at the path, whatever it is.
    There,
    /// Nothing is at the path any more.
    Gone,
}

/// What somebody compares with, as the state writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meant {
    pub text: String,
    /// The part is one of several variants, so its name alone stands also for one with data: `go` for
    /// `{"go": {"speed": 3}}`.
    pub variant: bool,
}

impl Meant {
    /// Whether a value that is there fits. The error says why the two have no order.
    pub fn fits(&self, compare: Compare, value: &Value) -> Result<bool, String> {
        let fits = compare.fits(value, &self.text)?;
        let name = value.as_object().filter(|map| self.variant && map.len() == 1).and_then(|map| map.keys().next());
        match (name, compare) {
            (Some(name), Compare::Equal | Compare::In) => Ok(fits || compare.fits(&name.as_str().into(), &self.text)?),
            (Some(name), Compare::NotEqual) => Ok(fits && compare.fits(&name.as_str().into(), &self.text)?),
            _ => Ok(fits),
        }
    }
}

impl Compare {
    /// What [`read`](Self::read) takes.
    pub const WORDS: &str = "eq, ne, lt, le, gt, ge, in, there or gone";

    /// `None` when it is no comparison. The words need no quotes in a shell.
    pub fn read(text: &str) -> Option<Self> {
        Some(match text {
            "==" | "=" | "eq" => Self::Equal,
            "!=" | "ne" => Self::NotEqual,
            "<" | "lt" => Self::Less,
            "<=" | "le" => Self::AtMost,
            ">" | "gt" => Self::Greater,
            ">=" | "ge" => Self::AtLeast,
            "in" => Self::In,
            "there" => Self::There,
            "gone" => Self::Gone,
            _ => return None,
        })
    }

    /// Whether it needs no value to compare with.
    pub fn is_alone(self) -> bool {
        matches!(self, Self::There | Self::Gone)
    }

    /// Whether it asks for the same, and not for an order.
    pub fn is_for_same(self) -> bool {
        matches!(self, Self::Equal | Self::NotEqual | Self::In)
    }

    /// Whether a value that is there fits the one that the client wrote. The error says why the
    /// two have no order.
    pub fn fits(self, value: &Value, wanted: &str) -> Result<bool, String> {
        if self.is_alone() {
            return Ok(self == Self::There);
        }
        if self == Self::In {
            let Ok(Value::Array(all)) = serde_json::from_str(wanted) else {
                return Err(format!("`in` needs a list such as [1, 2], not {wanted}"));
            };
            let text = |one: &Value| one.as_str().map_or_else(|| one.to_string(), str::to_owned);
            return Ok(all.iter().any(|one| Self::Equal.fits(value, &text(one)) == Ok(true)));
        }
        // Wide enough for every whole number of the state and the one after it.
        let whole = value.as_i64().map(i128::from).or(value.as_u64().map(i128::from));
        let target = wanted.parse::<i128>().ok();
        let order = match (whole, target) {
            (Some(value), Some(wanted)) => Some(value.cmp(&wanted)),
            _ => match (number(value), wanted.parse::<f64>()) {
                // Rounding is monotone but can turn distinct values into a tie.
                (Some(a), Ok(b)) if (whole.is_some() || target.is_some()) && a == b && a.is_finite() => {
                    let integer = whole.map_or_else(|| format!("{a:.0}"), |v| v.to_string());
                    Some(compare_decimal(&integer, wanted))
                }
                (Some(value), Ok(wanted)) => value.partial_cmp(&wanted),
                _ => {
                    let same = value.as_str() == Some(wanted)
                        || serde_json::from_str::<Value>(wanted).is_ok_and(|wanted| wanted == *value);
                    return match self {
                        Self::Equal => Ok(same),
                        Self::NotEqual => Ok(!same),
                        _ => Err(format!("cannot tell whether {value} is more or less than {wanted}")),
                    };
                }
            },
        };
        // NaN has no order and equals nothing.
        Ok(match self {
            Self::Equal => order.is_some_and(|order| order.is_eq()),
            Self::NotEqual => order.is_none_or(|order| order.is_ne()),
            Self::Less => order.is_some_and(|order| order.is_lt()),
            Self::AtMost => order.is_some_and(|order| order.is_le()),
            Self::Greater => order.is_some_and(|order| order.is_gt()),
            Self::AtLeast => order.is_some_and(|order| order.is_ge()),
            Self::In | Self::There | Self::Gone => self == Self::There,
        })
    }
}

/// Break a tie between an integer and a validated decimal without rounding either.
/// Compare the number of digits before the point, then the significant digits.
fn compare_decimal(integer: &str, decimal: &str) -> std::cmp::Ordering {
    let unsigned = decimal.trim_start_matches(['-', '+']);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).map_or((unsigned, 0), |(m, e)| {
        // An exponent that overflows can only tie a finite number at zero.
        (m, e.parse::<i64>().unwrap_or(i64::MIN))
    });
    let point = mantissa.find('.').unwrap_or(mantissa.len());
    let digits = mantissa.replace('.', "");
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return std::cmp::Ordering::Equal; // Includes both signs of zero.
    }
    let magnitude = integer.trim_start_matches('-');
    let order = if magnitude == "0" {
        std::cmp::Ordering::Less
    } else {
        let places = point as i64 - (digits.len() - significant.len()) as i64 + exponent;
        (magnitude.len() as i64)
            .cmp(&places)
            .then_with(|| magnitude.trim_end_matches('0').cmp(significant.trim_end_matches('0')))
    };
    if decimal.starts_with('-') { order.reverse() } else { order }
}

/// JSON has no infinity and no NaN, so they arrive as texts.
fn number(value: &Value) -> Option<f64> {
    match value.as_str() {
        Some(text @ ("inf" | "-inf" | "NaN" | "nan")) => text.parse().ok(),
        _ => value.as_f64(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comparisons() {
        let fits = |value: Value, compare: &str, wanted: &str| Compare::read(compare).unwrap().fits(&value, wanted);
        for (value, compare, wanted, expected) in [
            (json!(3), "==", "3", true),
            (json!(3), "eq", "3.0", true),
            (json!(3.5), "gt", "3", true),
            (json!(-2), "<", "-1.5", true),
            (json!(-2), ">=", "-2", true),
            (json!(2), "le", "1", false),
            // Beyond what an f64 can tell apart.
            (json!(9_007_199_254_740_993_i64), "==", "9007199254740992", false),
            (json!(9_007_199_254_740_993_i64), ">", "9007199254740992.0", true),
            (json!(9_007_199_254_740_993_i64), "eq", "9007199254740993.0", true),
            (json!(9_007_199_254_740_992_f64), "<", "9007199254740993", true),
            (json!(1), "<", "+000.1000000000000000001e1", true),
            (json!(100), "eq", "0.00100E+5", true),
            (json!(1e100), "eq", "1e100", true),
            (json!(0), "gt", "-1e-900", true),
            (json!(0), "eq", "-0.0", true),
            (json!(i64::MIN), ">", "-9223372036854775808.5", true),
            (json!(u64::MAX), "lt", "1.8446744073709551616e19", true),
            (json!(i64::MAX), "==", "9223372036854775808", false),
            (json!(i64::MAX), "<", "9223372036854775808", true),
            (json!(u64::MAX), "==", "18446744073709551615", true),
            (json!("inf"), ">", "1e300", true),
            (json!("NaN"), "==", "NaN", false),
            (json!("NaN"), "!=", "1", true),
            (json!("NaN"), "<", "1", false),
            (json!("docked"), "==", "docked", true),
            (json!("docked"), "ne", "flying", true),
            (json!("12"), "eq", "12", true),
            (json!(true), "eq", "true", true),
            (json!(null), "eq", "null", true),
            (json!([1, 2]), "eq", "[1, 2]", true),
            (json!("won"), "in", r#"["won", "lost"]"#, true),
            (json!("fight"), "in", r#"["won", "lost"]"#, false),
            (json!(2.0), "in", "[1, 2]", true),
        ] {
            assert_eq!(fits(value.clone(), compare, wanted), Ok(expected), "{value} {compare} {wanted}");
        }
        let link = json!({"link": {"name": "door"}});
        let variant = |compare: &str, text: &str, variant: bool| {
            Meant { text: text.into(), variant }.fits(Compare::read(compare).unwrap(), &link)
        };
        assert_eq!((variant("eq", "link", true), variant("ne", "link", true)), (Ok(true), Ok(false)));
        assert_eq!((variant("in", r#"["link"]"#, true), variant("eq", "link", false)), (Ok(true), Ok(false)));
        assert!(fits(json!("docked"), "<", "3").is_err());
        assert!(fits(json!(3), "<", "docked").is_err());
        assert!(Compare::read("=>").is_none());
        assert_eq!((fits(json!(null), "there", ""), fits(json!(3), "gone", "")), (Ok(true), Ok(false)));
    }
}
