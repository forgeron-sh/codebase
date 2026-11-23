# Architecture of the Rust-only shop

The same shop as `examples/shop`, without the web: three crates in one Cargo workspace.
Every crate is listed here, and `codebase check` fails when one is missing.

## Crates

- `crates/catalog`: products and prices. It depends on no other crate.
- `crates/pricing`: discount and tax computation, in integer cents.
- `crates/checkout`: builds an order from the catalog and prices it with the pricing crate.

## The graph

The catalog is a leaf. The pricing crate has one dependent, the checkout.
