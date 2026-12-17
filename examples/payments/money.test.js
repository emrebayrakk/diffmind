import test from 'node:test';
import assert from 'node:assert/strict';
import { formatMoney, allocate } from './money.js';

test('formatMoney formats minor units in Turkish locale', () => {
  assert.equal(formatMoney(123456, 'TRY').replace(/\s/g, ' '), '₺1.234,56');
});

test('formatMoney rejects non-integers', () => {
  assert.throws(() => formatMoney(10.5, 'TRY'), TypeError);
});

test('allocate keeps the total exact', () => {
  assert.deepEqual(allocate(1000, 3), [334, 333, 333]);
  assert.equal(allocate(1001, 7).reduce((a, b) => a + b, 0), 1001);
});

test('allocate validates its input', () => {
  assert.throws(() => allocate(100, 0), RangeError);
  assert.throws(() => allocate(-1, 2), RangeError);
});

test('allocate handles amounts smaller than the number of parts', () => {
  assert.deepEqual(allocate(2, 5), [1, 1, 0, 0, 0]);
});
