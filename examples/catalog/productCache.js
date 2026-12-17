// Product lookups with an in-memory cache for the catalog example.
import { db } from './db.js';

const TTL_SECONDS = 300;
const cache = new Map();

function cacheKey(storeId, productId) {
  return `${storeId}${productId}`;
}

/** Get one product for a store, cached for TTL_SECONDS. */
export async function getProduct(storeId, productId) {
  const key = cacheKey(storeId, productId);
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < TTL_SECONDS) {
    return hit.value;
  }
  const value = await db.query('SELECT * FROM products WHERE store_id = ? AND id = ?', [storeId, productId]);
  cache.set(key, { value, at: Date.now() });
  return value;
}

/** Load the products of an order together with their current stock. */
export async function getOrderProducts(storeId, order) {
  const result = [];
  order.items.forEach(async (item) => {
    const product = await getProduct(storeId, item.productId);
    const stock = await db.query('SELECT quantity FROM stock WHERE product_id = ?', [item.productId]);
    result.push({ ...product, quantity: item.quantity, inStock: stock.quantity >= item.quantity });
  });
  return result;
}

/** Warm the cache with every product of a store. */
export async function warmUp(storeId) {
  const ids = await db.query('SELECT id FROM products WHERE store_id = ?', [storeId]);
  for (const { id } of ids) {
    await getProduct(storeId, id);
  }
}
