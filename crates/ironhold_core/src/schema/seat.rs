//! `SeatRef`: the name a designer gives a seat in RON (`"p1"` to `"p4"`). A leaf type: nothing here depends on `capabilities/`.

use serde::Deserialize;

/// How many seats exist: `"p1"` to `"p4"`. `capabilities::camera::MAX_SPLIT_PLAYERS` is this same number (one constant, so the seat names and the
/// split-screen cap can never drift apart).
pub const MAX_SEATS: u32 = 4;

/// The RON spelling of the seat with this 0-based index: `"p1"` for `0`. **The one place the `+1` of seat names lives**: every message, the `SeatRef`
/// spelling and `PlayerSlot::seat_name` go through it. Past p4 it keeps counting (`p5`), so a message about a bad value never panics.
pub fn seat_name(index: u32) -> String {
    format!("p{}", index.saturating_add(1))
}

/// A seat named in RON: `seat: "p2"`. Parses `"p1"` to `"p4"` (lowercase, exact); anything else is a parse error that says what to write.
/// `index()` is 0-based (`"p1"` is `0`), the number `PlayerSlot` carries at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct SeatRef(u32);

impl SeatRef {
    /// The seat for a 0-based index, or `None` past the last seat.
    pub fn from_index(index: u32) -> Option<Self> {
        (index < MAX_SEATS).then_some(Self(index))
    }

    /// Parses `"p1"` to `"p4"`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let number = text
            .strip_prefix('p')
            .filter(|n| n.len() == 1)
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| (1..=MAX_SEATS).contains(n));
        match number {
            Some(n) => Ok(Self(n - 1)),
            None => Err(format!("unknown seat {text:?}; write \"p1\" to \"p{MAX_SEATS}\"")),
        }
    }

    /// 0-based: `"p1"` is `0`.
    pub fn index(self) -> u32 {
        self.0
    }

    /// The RON spelling: `"p1"` for index 0.
    pub fn name(self) -> String {
        seat_name(self.0)
    }
}

impl TryFrom<String> for SeatRef {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text)
    }
}

impl std::fmt::Display for SeatRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", seat_name(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_p1_to_p4() {
        for (text, index) in [("p1", 0), ("p2", 1), ("p3", 2), ("p4", 3)] {
            assert_eq!(SeatRef::parse(text).unwrap().index(), index);
        }
    }

    #[test]
    fn rejects_everything_else_with_a_hint() {
        for text in ["P2", "p0", "p5", "p", "p10", "2", "", " p1", "p1 "] {
            let err = SeatRef::parse(text).unwrap_err();
            assert!(err.contains("write \"p1\" to \"p4\""), "{text:?}: {err}");
        }
        assert_eq!(SeatRef::parse("P2").unwrap_err(), "unknown seat \"P2\"; write \"p1\" to \"p4\"");
    }

    #[test]
    fn ron_roundtrip_and_name() {
        let seat: SeatRef = ron::from_str("\"p3\"").unwrap();
        assert_eq!(seat.index(), 2);
        assert_eq!(seat.name(), "p3");
        assert_eq!(SeatRef::from_index(3).unwrap().to_string(), "p4");
        assert!(SeatRef::from_index(4).is_none());
        assert!(ron::from_str::<SeatRef>("\"P2\"").is_err());
    }
}
