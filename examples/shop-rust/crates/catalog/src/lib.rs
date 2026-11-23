//! Products and their prices, in integer cents.

/// A product of the shop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Product {
    pub id: &'static str,
    pub price_cents: u64,
}

/// What the shop sells.
pub const PRODUCTS: &[Product] = &[
    Product {
        id: "mug",
        price_cents: 1_200,
    },
    Product {
        id: "tee",
        price_cents: 2_500,
    },
];

/// The product with this id, if the shop sells it.
#[must_use]
pub fn find(id: &str) -> Option<Product> {
    PRODUCTS.iter().find(|product| product.id == id).copied()
}
