//! Validation of the complete ordered migration sequence.
use super::SqliteMigrationError;

// Validate the complete sequence before acquiring any native resources.
pub(super) fn validate_sequence(migrations: &[(i32, &str)]) -> Result<i32, SqliteMigrationError> {
    let supported = i32::try_from(migrations.len()).map_err(|_| SqliteMigrationError::InvalidSequence)?;
    for (index, (version, _)) in migrations.iter().enumerate() {
        if *version != (index + 1) as i32 {
            return Err(SqliteMigrationError::InvalidSequence);
        }
    }
    Ok(supported)
}

pub(super) fn validate_current_version(current: i32, supported: i32) -> Result<(), SqliteMigrationError> {
    if current < 0 || current > supported {
        return Err(SqliteMigrationError::UnsupportedVersion { found: current, supported });
    }
    Ok(())
}
