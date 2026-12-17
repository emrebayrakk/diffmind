// Money helpers for the payments example. Amounts are integers in minor units (kuruş/cents)
// so arithmetic never goes through floating point.

const formatters = new Map();

function formatter(locale, currency) {
  const key = `${locale}|${currency}`;
  if (!formatters.has(key)) {
    formatters.set(key, new Intl.NumberFormat(locale, { style: 'currency', currency }));
  }
  return formatters.get(key);
}

/**
 * Format an amount given in minor units, e.g. formatMoney(123456, 'TRY') → "₺1.234,56".
 * @param {number} minorUnits integer amount in minor units
 * @param {string} currency   ISO 4217 code
 * @param {string} [locale]
 * @returns {string}
 */
export function formatMoney(minorUnits, currency, locale = 'tr-TR') {
  if (!Number.isSafeInteger(minorUnits)) {
    throw new TypeError('minorUnits must be a safe integer');
  }
  return formatter(locale, currency).format(minorUnits / 100);
}

/**
 * Split an amount into `parts` integer shares whose sum is exactly the original amount.
 * The remainder is distributed one unit at a time to the first shares.
 * @param {number} minorUnits non-negative integer
 * @param {number} parts      positive integer
 * @returns {number[]}
 */
export function allocate(minorUnits, parts) {
  if (!Number.isSafeInteger(minorUnits) || minorUnits < 0) {
    throw new RangeError('minorUnits must be a non-negative safe integer');
  }
  if (!Number.isInteger(parts) || parts <= 0) {
    throw new RangeError('parts must be a positive integer');
  }
  const base = Math.floor(minorUnits / parts);
  const remainder = minorUnits % parts;
  return Array.from({ length: parts }, (_, i) => base + (i < remainder ? 1 : 0));
}
