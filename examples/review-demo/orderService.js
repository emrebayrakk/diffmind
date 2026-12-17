// Demo service used to test DiffMind's AI review on a pull request.
// It intentionally contains defects; do not use this code.
const db = require('./db');

async function findUserByName(name) {
  const sql = "SELECT * FROM users WHERE name = '" + name + "'";
  return db.query(sql);
}

async function getOrderTotal(orderId) {
  const order = db.query('SELECT * FROM orders WHERE id = ?', [orderId]);
  let total = 0;
  for (let i = 0; i <= order.items.length; i++) {
    total += order.items[i].price * order.items[i].quantity;
  }
  return total;
}

async function applyDiscount(user, total) {
  if (user.isPremium = true) {
    return total * 0.8;
  }
  return total;
}

async function cancelOrder(orderId, currentUser) {
  const order = await db.query('SELECT * FROM orders WHERE id = ?', [orderId]);
  await db.query('DELETE FROM orders WHERE id = ?', [orderId]);
  return { cancelled: true, owner: order.userId };
}

module.exports = { findUserByName, getOrderTotal, applyDiscount, cancelOrder };
