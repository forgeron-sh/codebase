//! An order: products from the catalog, priced by the pricing crate.

use catalog::find;
use pricing::{discounted, tax};

/// The total of one product with a discount and a tax rate, both in basis points.
#[must_use]
pub fn total(id: &str, discount_bp: u64, tax_bp: u64) -> Option<u64> {
    let product = find(id)?;
    let net = discounted(product.price_cents, discount_bp);
    Some(net.saturating_add(tax(net, tax_bp)))
}
