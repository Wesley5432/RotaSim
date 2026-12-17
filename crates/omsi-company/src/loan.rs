//! The bank loan the career starts with (the first vehicle is financed) and any taken later:
//! the Price table, as Brazilian banks write it - equal monthly installments, interest on the
//! balance left.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loan {
    /// What was borrowed (cents).
    pub principal: i64,
    /// Interest a month in hundredths of a percent (150 = 1.5 % a month).
    pub monthly_rate_bp: u32,
    /// Months to pay it in.
    pub months: u32,
    /// Months paid so far.
    pub paid_months: u32,
    /// What is still owed (cents).
    pub balance: i64,
}

impl Loan {
    pub fn new(principal: i64, monthly_rate_bp: u32, months: u32) -> Loan {
        Loan {
            principal: principal.max(0),
            monthly_rate_bp,
            months: months.max(1),
            paid_months: 0,
            balance: principal.max(0),
        }
    }

    fn rate(&self) -> f64 {
        self.monthly_rate_bp as f64 / 10_000.0
    }

    /// The fixed monthly installment (cents, rounded up to the cent).
    pub fn installment(&self) -> i64 {
        let (p, i, n) = (self.principal as f64, self.rate(), self.months as f64);
        let a = if i == 0.0 {
            p / n
        } else {
            p * i / (1.0 - (1.0 + i).powf(-n))
        };
        a.ceil() as i64
    }

    pub fn is_paid(&self) -> bool {
        self.balance <= 0 || self.paid_months >= self.months
    }

    /// Pay this month's installment: what it cost (the last one clears the balance exactly),
    /// or None when the loan is paid already.
    pub fn pay_month(&mut self) -> Option<i64> {
        if self.is_paid() {
            return None;
        }
        let interest = (self.balance as f64 * self.rate()).round() as i64;
        let last = self.paid_months + 1 >= self.months;
        let mut pay = self.installment();
        if last || pay - interest >= self.balance {
            pay = self.balance + interest;
        }
        self.balance -= pay - interest;
        self.paid_months += 1;
        Some(pay)
    }

    /// Everything still owed if paid off today (cents): the balance, with no further interest.
    pub fn payoff(&self) -> i64 {
        self.balance.max(0)
    }
}

/// The most a company may borrow at a level and reputation (cents): R$ 450.000 at the start,
/// more with each level and a good name.
pub fn credit_limit(level: u32, reputation: f32) -> i64 {
    let base = 450_000_00i64 + 250_000_00 * level.saturating_sub(1) as i64;
    let trust = 0.6 + 0.8 * (reputation.clamp(0.0, 100.0) / 100.0) as f64;
    (base as f64 * trust) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interest_free_loan_splits_evenly() {
        let mut l = Loan::new(120_000_00, 0, 12);
        assert_eq!(l.installment(), 10_000_00);
        let paid: i64 = std::iter::from_fn(|| l.pay_month()).sum();
        assert_eq!(paid, 120_000_00);
        assert!(l.is_paid());
        assert_eq!(l.pay_month(), None);
    }

    /// The Price table's textbook case: R$ 100.000 at 1 % a month over 12 months is
    /// R$ 8.884,88 a month.
    #[test]
    fn the_price_table_installment() {
        let l = Loan::new(100_000_00, 100, 12);
        // (888.487,88 cents rounded up to the cent)
        assert_eq!(l.installment(), 8_884_88);
    }

    #[test]
    fn paying_every_month_clears_the_balance_and_costs_the_interest() {
        let mut l = Loan::new(300_000_00, 150, 48);
        let mut total = 0;
        let mut months = 0;
        while let Some(p) = l.pay_month() {
            assert!(p > 0);
            total += p;
            months += 1;
        }
        assert_eq!(months, 48);
        assert_eq!(l.balance, 0);
        assert!(total > 300_000_00, "interest is paid: {total}");
        assert!(total < 300_000_00 * 2, "but not absurd: {total}");
    }

    #[test]
    fn credit_grows_with_level_and_reputation() {
        assert!(credit_limit(1, 50.0) < credit_limit(2, 50.0));
        assert!(credit_limit(1, 20.0) < credit_limit(1, 90.0));
        assert!(credit_limit(1, 0.0) > 0);
    }
}
