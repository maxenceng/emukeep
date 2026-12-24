//! A moment in UTC as a calendar date and a time of day, from the seconds since the Unix epoch.
//! Shared by whatever writes a timestamp, and owned by no context.

/// A calendar date and time of day in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: u64,
    pub minute: u64,
    pub second: u64,
}

impl Civil {
    /// The moment `seconds` after 1970-01-01T00:00:00Z.
    pub fn of(seconds: u64) -> Self {
        let (days, in_day) = (seconds / 86_400, seconds % 86_400);
        // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
        let shifted = i64::try_from(days).unwrap_or(0) + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        };
        Self {
            year: year_of_era + era * 400 + i64::from(month <= 2),
            month,
            day: day_of_year - (153 * month_index + 2) / 5 + 1,
            hour: in_day / 3_600,
            minute: in_day % 3_600 / 60,
            second: in_day % 60,
        }
    }

    /// `2026-12-24T10:00:00`.
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Civil;

    #[test]
    fn seconds_since_the_epoch_are_a_date_and_a_time() {
        assert_eq!(Civil::of(0).iso(), "1970-01-01T00:00:00");
        assert_eq!(Civil::of(1_798_106_400).iso(), "2026-12-24T10:00:00");
        assert_eq!(Civil::of(951_782_400).iso(), "2000-02-29T00:00:00");
        assert_eq!(Civil::of(951_868_799).iso(), "2000-02-29T23:59:59");
        assert_eq!(Civil::of(951_868_800).iso(), "2000-03-01T00:00:00");
    }
}
