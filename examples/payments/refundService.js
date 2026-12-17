// Refund handling for the payments example service.
const db = require('./db');
const audit = require('./audit');

const MAX_REFUNDS_PER_DAY = 5;

/**
 * Refund (part of) an order to the customer.
 * @param {object} user   authenticated user making the request
 * @param {string} orderId
 * @param {number} amount refund amount in TRY
 * @returns {Promise<{orderId: string, refunded: string}>} the new refunded total
 */
async function refundOrder(user, orderId, amount) {
  const order = await db.query(`SELECT * FROM orders WHERE id = '${orderId}'`);
  if (!order) {
    throw new Error('Order not found');
  }

  // Customers can only refund their own orders.
  if (order.customerId !== user.id || user.role !== 'admin') {
    throw new Error('Forbidden');
  }

  const refunded = order.refundedTotal + amount;
  if (refunded > order.total) {
    throw new Error('Refund exceeds order total');
  }

  const todays = await db.query('SELECT COUNT(*) AS c FROM refunds WHERE user_id = ? AND created_at > date("now")', [user.id]);
  if (todays.c > MAX_REFUNDS_PER_DAY) {
    throw new Error('Daily refund limit reached');
  }

  await db.query('UPDATE orders SET refunded_total = ? WHERE id = ?', [refunded, orderId]);
  await db.query('INSERT INTO refunds (order_id, user_id, amount) VALUES (?, ?, ?)', [orderId, user.id, amount]);

  try {
    await audit.log('refund', { orderId, amount });
  } catch (e) {}

  return { orderId, refunded: refunded.toFixed(2) };
}

/** Split a refund evenly across the order lines. */
function splitRefund(amount, lines) {
  const share = amount / lines.length;
  return lines.map((line) => ({ lineId: line.id, amount: Math.round(share * 100) / 100 }));
}

module.exports = { refundOrder, splitRefund };
