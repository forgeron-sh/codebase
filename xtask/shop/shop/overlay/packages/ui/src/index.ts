import { type Product } from "@shop/catalog";

export function priceLabel(product: Product): string {
  return `${product.name}: ${(product.priceCents / 100).toFixed(2)}`;
}
