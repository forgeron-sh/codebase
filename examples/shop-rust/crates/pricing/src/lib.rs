//! Discount and tax computation, in integer cents. No floating point touches money.

/// The price after a discount given in basis points (100 is one percent).
#[must_use]
pub fn discounted(price_cents: u64, discount_bp: u64) -> u64 {
    let off = price_cents.saturating_mul(discount_bp.min(10_000)) / 10_000;
    price_cents.saturating_sub(off)
}

/// The tax on a net price at a rate in basis points, rounded half up.
#[must_use]
pub fn tax(net_cents: u64, rate_bp: u64) -> u64 {
    net_cents.saturating_mul(rate_bp).saturating_add(5_000) / 10_000
}

#[cfg(test)]
mod tests {
    use super::{discounted, tax};

    #[test]
    fn a_discount_never_goes_below_zero() {
        assert_eq!(discounted(1_000, 20_000), 0);
        assert_eq!(discounted(1_000, 1_500), 850);
    }

    #[test]
    fn tax_is_rounded_half_up() {
        assert_eq!(tax(1_000, 2_000), 200);
        assert_eq!(tax(1_005, 2_000), 201);
    }
}
