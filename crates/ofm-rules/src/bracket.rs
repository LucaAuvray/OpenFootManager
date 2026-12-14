//! The knockout phase that follows a league phase: a fixed bracket.

/// Teams in the bracket after a league phase of `league_size`: 16 from 24 teams, 8 from 12, none
/// below (the competition is not held).
pub fn bracket_size(league_size: u32) -> u32 {
    match league_size {
        24.. => 16,
        12.. => 8,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_follows_league_phase_size() {
        assert_eq!(bracket_size(36), 16);
        assert_eq!(bracket_size(24), 16);
        assert_eq!(bracket_size(20), 8);
        assert_eq!(bracket_size(12), 8);
        assert_eq!(bracket_size(8), 0);
    }
}
