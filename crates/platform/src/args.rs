use klok_domain::OccurrenceId;
use uuid::Uuid;

/// Process launch mode parsed from command-line arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchMode {
    /// Normal GUI launch (scheduler may also pass `--ring`).
    Gui,
    /// Headless alarm trigger: `klok --ring <occurrence_id>`.
    Ring(OccurrenceId),
    /// Recognized `--ring` flag with an invalid or missing identifier.
    InvalidRing(String),
}

/// Parses arguments *excluding* the program name.
///
/// `--ring <uuid>` may appear alone or alongside other flags. Unknown flags
/// are ignored so desktop-shell integrations can add their own arguments.
pub fn parse_launch_mode<I, S>(args: I) -> LaunchMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_owned())
        .collect();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--ring" {
            let value = args.get(index + 1);
            return match value {
                None => LaunchMode::InvalidRing("--ring requer um occurrence_id".to_owned()),
                Some(value) => match Uuid::parse_str(value) {
                    Ok(uuid) => LaunchMode::Ring(OccurrenceId::from_uuid(uuid)),
                    Err(_) => LaunchMode::InvalidRing(format!(
                        "occurrence_id inválido para --ring: {value}"
                    )),
                },
            };
        }
        index += 1;
    }
    LaunchMode::Gui
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gui_and_ring_modes() {
        assert_eq!(parse_launch_mode(["klok"]), LaunchMode::Gui);
        assert_eq!(parse_launch_mode(["--some-flag"]), LaunchMode::Gui);

        let id = OccurrenceId::from_uuid(Uuid::now_v7());
        assert_eq!(
            parse_launch_mode(["--ring", &id.to_string()]),
            LaunchMode::Ring(id)
        );
    }

    #[test]
    fn reports_invalid_ring_arguments() {
        assert!(matches!(
            parse_launch_mode(["--ring"]),
            LaunchMode::InvalidRing(_)
        ));
        assert!(matches!(
            parse_launch_mode(["--ring", "not-a-uuid"]),
            LaunchMode::InvalidRing(_)
        ));
    }
}
