import { findProduct } from "@shop/catalog";

// The quote comes from the Rust crate `crates/pricing`, built to WebAssembly. No package.json
// can say so: the edge is declared in codebase.toml, under `[project."apps/api"]`.
export function quote(id: string): { id: string; priceCents: number } | undefined {
  const product = findProduct(id);
  return product === undefined ? undefined : { id: product.id, priceCents: product.priceCents };
}
