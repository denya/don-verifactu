use core::fmt;

use crate::Invalid;

/// An amount in euro cents, within the 12 integer digits that the AEAT schema admits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cents(i64);

impl Cents {
    /// Largest absolute amount: 999 999 999 999.99 EUR.
    pub const MAX: i64 = 99_999_999_999_999;

    /// Takes a number of cents.
    pub fn new(cents: i64) -> Result<Self, Invalid> {
        if cents.unsigned_abs() <= Self::MAX.unsigned_abs() {
            Ok(Self(cents))
        } else {
            Err(Invalid::new("amount", "más de 12 dígitos enteros"))
        }
    }

    /// The number of cents.
    pub const fn get(self) -> i64 {
        self.0
    }

    /// This amount times `numerator / denominator`, rounded to the nearest cent, halves away from zero, so that an amount and
    /// its opposite round to opposite results.
    pub fn scaled(self, numerator: u32, denominator: u32) -> Result<Self, Invalid> {
        let bad = || Invalid::new("amount", "fuera de rango");
        let product = i128::from(self.0).checked_mul(i128::from(numerator)).ok_or_else(bad)?;
        let denominator = i128::from(denominator);
        let half = product.signum().checked_mul(denominator / 2).ok_or_else(bad)?;
        let rounded = product.checked_add(half).and_then(|n| n.checked_div(denominator)).ok_or_else(bad)?;
        Self::new(i64::try_from(rounded).map_err(|_| bad())?)
    }

    /// Exact sum, or an error when it leaves the range of the schema.
    pub fn sum(items: impl IntoIterator<Item = Self>) -> Result<Self, Invalid> {
        items.into_iter().try_fold(Self(0), |a, b| Self::new(a.0.saturating_add(b.0)))
    }
}

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(f, "{sign}{}.{:02}", abs / 100, abs % 100)
    }
}

/// An IVA rate in force for invoices issued from 2025 on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    /// 0 %
    Zero,
    /// 4 %
    SuperReduced,
    /// 10 %
    Reduced,
    /// 21 %
    General,
}

impl Rate {
    /// Takes basis points: `2100` is 21 %.
    pub fn from_bps(bps: u32) -> Result<Self, Invalid> {
        match bps {
            0 => Ok(Self::Zero),
            400 => Ok(Self::SuperReduced),
            1000 => Ok(Self::Reduced),
            2100 => Ok(Self::General),
            _ => Err(Invalid::new("rateBps", "tipos admitidos: 0, 400, 1000 y 2100")),
        }
    }

    /// The rate as the record writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zero => "0.00",
            Self::SuperReduced => "4.00",
            Self::Reduced => "10.00",
            Self::General => "21.00",
        }
    }

    const fn percent(self) -> i64 {
        match self {
            Self::Zero => 0,
            Self::SuperReduced => 4,
            Self::Reduced => 10,
            Self::General => 21,
        }
    }

    /// Whether `tax` is this rate of `base` within the 10.00 EUR that the AEAT tolerates, and with the same sign.
    pub fn matches(self, base: Cents, tax: Cents) -> bool {
        let expected = base.0.saturating_mul(self.percent()) / 100;
        let same_sign = tax.0 == 0 || base.0.signum() == tax.0.signum();
        same_sign && expected.abs_diff(tax.0) <= 1000
    }
}
