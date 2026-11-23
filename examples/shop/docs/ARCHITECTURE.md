# Architecture of the shop

The shop is a polyglot monorepo: TypeScript for what customers and staff see, Rust for the money.
Every project of the repository is listed here, and `codebase check` fails when one is missing.

## Apps

An app is deployed, never imported.

- `apps/storefront`: the customer site. It lists products and takes the order.
- `apps/admin`: the back office, where staff edit the catalog and read the stock.
- `apps/api`: the HTTP API behind both sites. It asks the pricing crate for every quote.

## Packages

- `packages/catalog`: products and prices, as types and data.
- `packages/ui`: the components the sites share. It is published under the MIT licence.

## Crates

- `crates/pricing`: discount and tax computation, in integer cents.

## The graph

The storefront depends on the catalog and the shared UI, nothing else. The pricing crate has one
dependent, the API, through an edge that `codebase.toml` declares because no manifest can.
