#![allow(
    clippy::arithmetic_side_effects,
    reason = "calendar arithmetic on years 1970 to 9999, far from the limits of i64; every day of the range is tested"
)]
use core::fmt;

use crate::Invalid;

/// A calendar date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i64,
    month: i64,
    day: i64,
}

impl Date {
    /// Reads `YYYY-MM-DD`.
    pub fn parse(field: &'static str, iso: &str) -> Result<Self, Invalid> {
        let bad = || Invalid::new(field, format!("«{iso}» no es una fecha AAAA-MM-DD"));
        let shape = iso.len() == 10
            && iso.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
        if !shape {
            return Err(bad());
        }
        let mut parts = iso.split('-').map(str::parse::<i64>);
        let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) = (parts.next(), parts.next(), parts.next()) else {
            return Err(bad());
        };
        let date = Self { year, month, day };
        // A date is real when it survives the round trip through a day count.
        if year >= 1970 && (1..=12).contains(&month) && Self::from_days(date.days()) == date { Ok(date) } else { Err(bad()) }
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub const fn days(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((self.month + 9) % 12) + 2) / 5 + self.day - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    /// The date of a day count (`civil_from_days`).
    pub const fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Self { year, month, day: doy - (153 * mp + 2) / 5 + 1 }
    }

    /// The calendar year.
    pub const fn year(self) -> i64 {
        self.year
    }

    /// `YYYY-MM-DD`.
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// `DD-MM-YYYY`, as the AEAT writes dates.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}-{:02}-{:04}", self.day, self.month, self.year)
    }
}

/// The official time of the place where the invoices are issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// Mainland Spain, the Balearic Islands, Ceuta and Melilla.
    Peninsula,
    /// The Canary Islands.
    Canarias,
}

/// The moment in which a record is generated, to the second, with its offset from UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    unix: i64,
    offset_hours: i64,
}

impl Stamp {
    /// Takes seconds since 1970-01-01 UTC. The offset follows the summer time of the European Union.
    pub fn new(unix: i64, zone: Zone) -> Self {
        // Summer time runs from the last Sunday of March to the last Sunday of October, both at 01:00 UTC.
        let year = Date::from_days(unix.div_euclid(86_400)).year;
        let last_sunday = |month| {
            let last = Date { year, month, day: 31 }.days();
            // 1970-01-01 was a Thursday.
            (last - (last + 4).rem_euclid(7)) * 86_400 + 3600
        };
        let summer = i64::from((last_sunday(3)..last_sunday(10)).contains(&unix));
        let standard = match zone {
            Zone::Peninsula => 1,
            Zone::Canarias => 0,
        };
        Self { unix, offset_hours: standard + summer }
    }

    /// Seconds since 1970-01-01 UTC.
    pub const fn unix(self) -> i64 {
        self.unix
    }

    /// The local calendar date.
    pub const fn date(self) -> Date {
        Date::from_days((self.unix + self.offset_hours * 3600).div_euclid(86_400))
    }
}

/// `YYYY-MM-DDThh:mm:ss+hh:00`.
impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = (self.unix + self.offset_hours * 3600).rem_euclid(86_400);
        let date = self.date().iso();
        write!(f, "{date}T{:02}:{:02}:{:02}+{:02}:00", s / 3600, s / 60 % 60, s % 60, self.offset_hours)
    }
}
