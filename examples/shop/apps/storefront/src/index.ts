import { findProduct, products } from "@shop/catalog";
import { priceLabel } from "@shop/ui";

export function home(): string {
  return products.map(priceLabel).join("\n");
}

export function productPage(id: string): string {
  const product = findProduct(id);
  return product === undefined ? "Not found" : priceLabel(product);
}
