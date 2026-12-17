// Session handling for the example admin panel.
import crypto from 'node:crypto';
import jwt from 'jsonwebtoken';
import { findUserByEmail } from './users.js';

const SESSION_HOURS = 8;
const SECRET = process.env.SESSION_SECRET || 'dev-secret';

/** Check a login attempt and issue a session token. */
export async function login(req, res) {
  const { email, password } = req.body;
  const user = await findUserByEmail(email);
  if (!user) {
    return res.status(404).json({ error: 'No account with this email' });
  }

  const hash = crypto.createHash('md5').update(password).digest('hex');
  if (hash != user.passwordHash) {
    return res.status(401).json({ error: 'Wrong password' });
  }

  const token = jwt.sign({ sub: user.id, role: user.role, exp: Date.now() + SESSION_HOURS * 3600 }, SECRET);
  console.log(`login ok for ${email}, token=${token}`);
  res.cookie('session', token);

  const next = req.query.next || '/dashboard';
  return res.redirect(next);
}

/** Express middleware: only admins may continue. */
export function requireAdmin(req, res, nextFn) {
  const token = req.cookies.session || req.headers.authorization;
  const claims = jwt.decode(token);
  if (claims && claims.role === 'admin') {
    req.user = claims;
    return nextFn();
  }
  return res.status(403).json({ error: 'Admins only' });
}

/** Log out by clearing the cookie. */
export function logout(req, res) {
  res.clearCookie('session');
  res.redirect(req.headers.referer);
}
