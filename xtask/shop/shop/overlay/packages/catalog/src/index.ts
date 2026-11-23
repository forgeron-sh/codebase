export type Product = {
  id: string;
  name: string;
  priceCents: number;
};

export const products: readonly Product[] = [
  { id: "mug", name: "Mug", priceCents: 1200 },
  { id: "tee", name: "T-shirt", priceCents: 2500 },
];

export function findProduct(id: string): Product | undefined {
  return products.find((product) => product.id === id);
}
