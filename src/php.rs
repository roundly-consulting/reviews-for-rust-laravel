//! The PHP twin's number encodings, so stored values and JSON match it byte for byte.

use serde::Serializer;

/// Serializes a float as PHP's `json_encode` does: a whole number without a fraction (`5`, not
/// `5.0`), anything else in its shortest round-trip form (`4.333333333333333`).
pub(crate) fn serialize_float<S: Serializer>(value: f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        // In range and whole: the cast is exact.
        #[allow(clippy::cast_possible_truncation)]
        return serializer.serialize_i64(value as i64);
    }
    serializer.serialize_f64(value)
}

/// Serializes an optional float as [`serialize_float`] does, `null` when absent.
// Serde's `serialize_with` hands the field by reference.
#[allow(clippy::ref_option, clippy::trivially_copy_pass_by_ref)]
pub(crate) fn serialize_optional_float<S: Serializer>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serialize_float(*value, serializer),
        None => serializer.serialize_none(),
    }
}

/// The float PHP's PDO driver binds: the value printed with 14 significant digits (PHP's
/// `precision`), so `4.333333333333333` is stored as `4.3333333333333`.
pub(crate) fn pdo_float(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    format!("{value:.13e}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_print_like_php() {
        let print = |value: f64| {
            let mut out = Vec::new();
            let mut serializer = serde_json::Serializer::new(&mut out);
            serialize_float(value, &mut serializer).map(|()| String::from_utf8(out).unwrap_or_default())
        };
        assert_eq!(print(5.0).ok().as_deref(), Some("5"));
        assert_eq!(print(4.5).ok().as_deref(), Some("4.5"));
        assert_eq!(print(13.0 / 3.0).ok().as_deref(), Some("4.333333333333333"));
        assert!((pdo_float(13.0 / 3.0) - 4.333_333_333_333_3).abs() < f64::EPSILON);
        assert!(pdo_float(f64::NAN).is_nan());
    }
}
