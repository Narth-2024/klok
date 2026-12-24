//! Validation and defaults for user preferences stored in `app_settings`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::AppError;

pub type SettingsMap = BTreeMap<String, Value>;

pub const BOOLEAN_SETTING_KEYS: [&str; 5] = [
    "clock.showSeconds",
    "clock.showDate",
    "clock.use24Hour",
    "behavior.closeToTray",
    "behavior.notifications",
];

pub const VOLUME_SETTING_KEYS: [&str; 2] = ["audio.masterVolume", "audio.previewVolume"];

/// Default values merged in front of the persisted settings.
pub fn default_settings() -> SettingsMap {
    let mut map = SettingsMap::new();
    map.insert("clock.showSeconds".to_owned(), json!(true));
    map.insert("clock.showDate".to_owned(), json!(true));
    map.insert("clock.use24Hour".to_owned(), json!(true));
    map.insert("audio.masterVolume".to_owned(), json!(1.0));
    map.insert("audio.previewVolume".to_owned(), json!(0.7));
    map.insert("behavior.closeToTray".to_owned(), json!(false));
    map.insert("behavior.notifications".to_owned(), json!(true));
    map.insert("timer.maxActive".to_owned(), json!(5));
    map
}

/// Validates one setting key/value pair. Unknown keys and out-of-range values
/// are rejected before touching persistence or an imported backup.
pub fn validate_setting(key: &str, value: &Value) -> Result<(), AppError> {
    if BOOLEAN_SETTING_KEYS.contains(&key) {
        return if value.is_boolean() {
            Ok(())
        } else {
            Err(AppError::Validation(format!(
                "configuração {key} deve ser booleana"
            )))
        };
    }
    if VOLUME_SETTING_KEYS.contains(&key) {
        return match value.as_f64() {
            Some(volume) if (0.0..=1.0).contains(&volume) => Ok(()),
            _ => Err(AppError::Validation(format!(
                "configuração {key} deve ser um número entre 0 e 1"
            ))),
        };
    }
    match key {
        "timer.maxActive" => match value.as_u64() {
            Some(limit) if (1..=20).contains(&limit) => Ok(()),
            _ => Err(AppError::Validation(
                "timer.maxActive deve ser um inteiro entre 1 e 20".to_owned(),
            )),
        },
        _ => Err(AppError::Validation(format!(
            "configuração desconhecida: {key}"
        ))),
    }
}

/// Validates all settings present in a backup document.
pub fn validate_settings(settings: &SettingsMap) -> Result<(), AppError> {
    for (key, value) in settings {
        validate_setting(key, value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        validate_settings(&default_settings()).unwrap();
    }

    #[test]
    fn rejects_unknown_keys_and_invalid_values() {
        assert!(validate_setting("clock.use24Hour", &json!("yes")).is_err());
        assert!(validate_setting("audio.masterVolume", &json!(1.5)).is_err());
        assert!(validate_setting("audio.previewVolume", &json!(f64::NAN)).is_err());
        assert!(validate_setting("timer.maxActive", &json!(0)).is_err());
        assert!(validate_setting("timer.maxActive", &json!(21)).is_err());
        assert!(validate_setting("unknown.key", &json!(true)).is_err());
        assert!(validate_setting("timer.maxActive", &json!(20)).is_ok());
    }
}
