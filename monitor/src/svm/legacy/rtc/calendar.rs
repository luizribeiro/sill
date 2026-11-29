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

    pub(super) fn at(seconds: u64) -> Self {
        let seconds = seconds % CYCLE_SECONDS;
        let days = seconds / DAY_SECONDS;
        let mut year = FIRST_YEAR + (days / 366) as u16;
        let mut day = days - (days_before(year) - days_before(FIRST_YEAR));
        while day >= year_days(year) {
            day -= year_days(year);
            year += 1;
        }
        let mut month = 1;
        while day >= month_days(year, month) {
            day -= month_days(year, month);
            month += 1;
        }
        Self {
            year,
            month,
            day: day as u8 + 1,
            hour: (seconds / 3600 % 24) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
        }
    }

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

#[cfg(test)]
#[test]
fn date_round_trips_every_day_in_a_gregorian_cycle() {
    for day in 0..146_097 {
        let seconds = day * DAY_SECONDS + 12 * 3600 + 13 * 60 + 14;
        assert_eq!(Date::at(seconds).seconds(), Some(seconds));
    }
    assert_eq!(Date::at(CYCLE_SECONDS).seconds(), Some(0));
}

#[cfg(test)]
#[test]
fn century_rollover_and_non_leap_century_are_gregorian() {
    let last = Date {
        year: 2099,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 59,
    };
    let next = Date::at(last.seconds().unwrap() + 1);
    assert_eq!(
        (next.year, next.month, next.day, next.hour),
        (2100, 1, 1, 0)
    );
    let impossible = Date {
        year: 2100,
        month: 2,
        day: 29,
        ..next
    };
    assert_eq!(impossible.seconds(), None);
    let feb_end = Date {
        day: 28,
        ..impossible
    };
    assert_eq!(Date::at(feb_end.seconds().unwrap() + DAY_SECONDS).month, 3);
}
