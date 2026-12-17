import { clsx } from 'clsx';
import { t, currentLanguage } from '@/i18n';

export const cn = (...a) => clsx(a);

export function timeAgo(iso) {
  if (!iso) return '—';
  const ts = new Date(iso).getTime();
  if (Number.isNaN(ts)) return '—';
  const s = Math.round((Date.now() - ts) / 1000);
  const abs = Math.abs(s);
  const units = { m: t('min'), h: t('hr'), d: t('days') };
  const unit = (n, u) => (u === 'd' && n === 1 && currentLanguage() === 'en' ? 'day' : units[u]);
  const fmt = (n, u) => (s >= 0 ? t('{n} {u} ago', { n, u: unit(n, u) }) : t('in {n} {u}', { n, u: unit(n, u) }));
  if (abs < 45) return s >= 0 ? t('just now') : t('in a moment');
  if (abs < 3600) return fmt(Math.round(abs / 60), 'm');
  if (abs < 86400) return fmt(Math.round(abs / 3600), 'h');
  if (abs < 86400 * 30) return fmt(Math.round(abs / 86400), 'd');
  return new Date(iso).toLocaleDateString(currentLanguage() === 'tr' ? 'tr-TR' : 'en-US');
}

export function shortSha(sha) {
  return sha ? sha.slice(0, 8) : '—';
}

export const SEVERITIES = ['critical', 'high', 'medium', 'low', 'informational'];
export const CATEGORIES = ['bug', 'security', 'performance', 'reliability', 'database', 'business_logic', 'architecture', 'maintainability', 'testing'];

/** Turn an enum value (e.g. "awaiting_approval") into a translated label. */
export function labelize(s) {
  if (!s) return '';
  return t(String(s).replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase()));
}

/** Short severity label ("informational" → "Info"), translated. */
export function sevLabel(s) {
  return s === 'informational' ? t('Info') : labelize(s);
}

/** Translated value for a few free-form backend enums (connection status, comment kinds, sources). */
export function enumLabel(s) {
  if (!s) return '';
  if (String(s).startsWith('error: ')) return `${t('Error')}: ${labelize(s.slice(7))}`;
  if (String(s).startsWith('review:')) return `${t('Review')}: ${labelize(s.slice(7))}`;
  return labelize(s);
}

export function lines(text) {
  return (text || '').split(/[\n,]/).map((s) => s.trim()).filter(Boolean);
}

export function downloadText(filename, text) {
  const blob = new Blob([text], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const LANG_BY_EXT = {
  cs: 'csharp', rs: 'rust', js: 'javascript', mjs: 'javascript', cjs: 'javascript', jsx: 'javascript', ts: 'typescript', tsx: 'typescript',
  py: 'python', go: 'go', java: 'java', kt: 'kotlin', rb: 'ruby', php: 'php', swift: 'swift', c: 'c', h: 'c', cpp: 'cpp', hpp: 'cpp', cc: 'cpp',
  sql: 'sql', json: 'json', yml: 'yaml', yaml: 'yaml', xml: 'xml', csproj: 'xml', html: 'xml', cshtml: 'xml', razor: 'xml', css: 'css',
  scss: 'scss', md: 'markdown', sh: 'bash', ps1: 'powershell', toml: 'ini', dart: 'dart', vue: 'xml',
};

export function languageForPath(path) {
  const ext = (path || '').split('.').pop()?.toLowerCase();
  return LANG_BY_EXT[ext] || null;
}
