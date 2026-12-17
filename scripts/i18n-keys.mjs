// Lists every translation key used in src/ (t('...') calls + enum labels rendered via labelize()).
import fs from 'node:fs';
import path from 'node:path';

export const ENUM_VALUES = [
  'pending', 'fetching', 'preparing', 'analyzing', 'validating', 'awaiting_approval', 'publishing', 'completed', 'partially_completed', 'skipped', 'failed', 'cancelled', 'running', 'stale',
  'open', 'approved', 'ignored', 'rejected', 'reviewed', 'published', 'publish_failed',
  'bug', 'security', 'performance', 'reliability', 'database', 'business_logic', 'architecture', 'maintainability', 'testing',
  'critical', 'high', 'medium', 'low', 'informational',
  'opened', 'reopened', 'new_commits', 'ready_for_review', 'label_added', 'target_branch_changed', 'manual',
  'light', 'standard', 'deep', 'selective', 'full_auto', 'auto',
  'connection · created', 'connection · updated', 'connection · deleted', 'project · imported', 'project · deleted', 'project · settings_updated',
  'provider · created', 'privacy · consent_granted', 'privacy · consent_revoked', 'settings · updated', 'automation · paused', 'automation · resumed',
  'automation · recovered', 'connected', 'untested', 'unknown', 'general', 'inline', 'summary', 'review_comment', 'approved', 'commented', 'changes_requested', 'dismissed', 'merged', 'closed', 'automation', 'local', 'not_found', 'invalid', 'auth', 'forbidden', 'rate_limited', 'remote', 'network', 'ai', 'ai_output', 'process', 'timeout', 'privacy', 'vault', 'git', 'other', 'review · completed', 'publish · auto', 'publish · manual', 'history · cleared', 'config · imported',
];

// Labels rendered through a variable, e.g. t(kind.label) for PROVIDER_KINDS.
export const DYNAMIC_KEYS = ['Claude Code CLI', 'Gemini CLI', 'OpenAI Codex CLI', 'Custom CLI agent', 'OpenAI API', 'Anthropic API', 'Google Gemini API', 'OpenAI-compatible API', 'Ollama', 'LM Studio', 'Local inference endpoint'];

export const titleCase = (s) => s.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());

export function collectKeys(root = 'src') {
  const keys = new Set([...ENUM_VALUES.map(titleCase), ...DYNAMIC_KEYS]);
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) { if (!['test', 'i18n'].includes(e.name)) walk(p); continue; }
      if (!/\.(jsx?|mjs)$/.test(e.name)) continue;
      const src = fs.readFileSync(p, 'utf8');
      for (const m of src.matchAll(/(?<![\w.])t\('((?:[^'\\]|\\.)*)'/g)) keys.add(m[1].replace(/\\'/g, "'").replace(/\\\\/g, '\\'));
    }
  };
  walk(root);
  return [...keys].sort();
}

if (process.argv[1] && process.argv[1].endsWith('i18n-keys.mjs')) {
  const tr = (await import(new URL('../src/i18n/tr.js', import.meta.url))).default;
  const keys = collectKeys();
  const missing = keys.filter((k) => !(k in tr));
  console.log(JSON.stringify(process.argv.includes('--missing') ? missing : keys, null, 1));
  console.error(`${keys.length} keys, ${missing.length} missing`);
}
