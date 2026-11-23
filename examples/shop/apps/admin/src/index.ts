import { products } from "@shop/catalog";
import { priceLabel } from "@shop/ui";

export function stockReport(): string {
  return products.map(priceLabel).join("\n");
}
