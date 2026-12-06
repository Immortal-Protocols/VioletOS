//! A current fix from the foreground-only VioletOS location service.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Location {
    Fix(Point),
    TestFix(Point),
    Acquiring,
    Denied,
    Unavailable,
}

impl Location {
    pub fn read() -> Self {
        Self::parse(&crate::sys("location"))
    }
    fn parse(reply: &str) -> Self {
        let mut fields = reply.split_whitespace();
        match fields.next() {
            Some(kind @ ("fix" | "test-fix")) => {
                let mut coord = || {
                    fields
                        .next()
                        .filter(|s| s.len() == 16)
                        .and_then(|s| u64::from_str_radix(s, 16).ok())
                        .map(f64::from_bits)
                };
                let (Some(lat), Some(lon)) = (coord(), coord()) else {
                    return Self::Unavailable;
                };
                if fields.next().is_some()
                    || !(-90.0..=90.0).contains(&lat)
                    || !(-180.0..=180.0).contains(&lon)
                {
                    return Self::Unavailable;
                }
                let point = Point { lat, lon };
                if kind == "fix" {
                    Self::Fix(point)
                } else {
                    Self::TestFix(point)
                }
            }
            Some("acquiring") => Self::Acquiring,
            Some("error") => Self::Denied,
            _ => Self::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_coordinate_without_valid_fix() {
        assert_eq!(
            Location::parse("error not allowed (needs location)"),
            Location::Denied
        );
        for s in [
            "fix",
            "fix 7ff8000000000000 0000000000000000",
            "unavailable",
        ] {
            assert_eq!(Location::parse(s), Location::Unavailable);
        }
        assert_eq!(
            Location::parse("fix 0000000000000000 0000000000000000"),
            Location::Fix(Point { lat: 0., lon: 0. })
        );
    }
}
