const FIRST_YEAR: u16 = 2000;
const LAST_YEAR: u16 = FIRST_YEAR + 399;
const DAY_SECONDS: u64 = 86_400;
pub(super) const CYCLE_SECONDS: u64 = 146_097 * DAY_SECONDS;

#[derive(Clone, Copy)]
pub(super) struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Date {
    pub(super) const EPOCH: Self = Self {
        year: 2024,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };

    pub(super) fn seconds(self) -> Option<u64> {
        let days = self.days()?;
        if self.hour >= 24 || self.minute >= 60 || self.second >= 60 {
            return None;
        }
        Some(
            days * DAY_SECONDS
                + 3600 * u64::from(self.hour)
                + 60 * u64::from(self.minute)
                + u64::from(self.second),
        )
    }

    pub(super) fn weekday(self) -> Option<u8> {
        // CMOS numbers Sunday first, and 2000-01-01 was Saturday.
        Some(((self.days()? + 6) % 7) as u8 + 1)
    }

    fn days(self) -> Option<u64> {
        if !(FIRST_YEAR..=LAST_YEAR).contains(&self.year)
            || self.day == 0
            || u64::from(self.day) > month_days(self.year, self.month)
        {
            return None;
        }
        let months: u64 = (1..self.month)
            .map(|month| month_days(self.year, month))
            .sum();
        Some(days_before(self.year) - days_before(FIRST_YEAR) + months + u64::from(self.day - 1))
    }
}

fn days_before(year: u16) -> u64 {
    let year = u64::from(year - 1);
    365 * year + year / 4 - year / 100 + year / 400
}

fn year_days(year: u16) -> u64 {
    days_before(year + 1) - days_before(year)
}

fn month_days(year: u16, month: u8) -> u64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => year_days(year) - 337,
        _ => 0,
    }
}

#[cfg(test)]
#[test]
fn epoch_matches_2024_january_first_and_its_weekday() {
    assert_eq!(Date::EPOCH.seconds(), Some((24 * 365 + 6) * DAY_SECONDS));
    assert_eq!(Date::EPOCH.weekday(), Some(2));
}
