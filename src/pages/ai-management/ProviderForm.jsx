import { useEffect, useState } from 'react';
import { Plus, X } from 'lucide-react';
import { Modal } from '@/components/common/Dialog';
import { Button, Field, Input, Select, Switch, Checkbox, TagInput } from '@/components/common/ui';
import { PROVIDER_KINDS } from '@/components/common/domain';
import { t } from '@/i18n';

const DEFAULT_ENDPOINTS = {
  openai: 'https://api.openai.com/v1',
  anthropic: 'https://api.anthropic.com',
  gemini: 'https://generativelanguage.googleapis.com',
  ollama: 'http://localhost:11434',
  lm_studio: 'http://localhost:1234/v1',
  local_endpoint: 'http://localhost:8080/v1',
};

const EMPTY_GENERIC = { executable: '', args: [], versionArgs: ['--version'], authStatusArgs: [], inputStrategy: 'stdin', outputFormat: 'text', outputField: null, env: [], workingDirectory: null, remoteAcknowledged: false };

export function ProviderForm({ open, onClose, initial, defaultKind, onSave }) {
  const [f, setF] = useState(null);
  const [apiKey, setApiKey] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    setApiKey('');
    setF(
      initial
        ? { ...initial, options: { customHeaders: [], ...initial.options, generic: initial.options.generic || (initial.kind === 'generic_cli' ? EMPTY_GENERIC : null) } }
        : { name: '', kind: defaultKind || 'claude_code', endpoint: '', model: '', enabled: true, isDefault: false, options: { timeoutSecs: 600, customHeaders: [], generic: null } },
    );
  }, [open, initial, defaultKind]);
  if (!f) return null;
  const kind = PROVIDER_KINDS.find((k) => k.value === f.kind);
  const isCli = kind?.category === 'cli';
  const isGeneric = f.kind === 'generic_cli';
  const needsEndpoint = ['openai_compatible', 'local_endpoint', 'ollama', 'lm_studio', 'openai', 'anthropic', 'gemini'].includes(f.kind);
  const needsKey = ['openai', 'anthropic', 'gemini', 'openai_compatible'].includes(f.kind);
  const opt = (patch) => setF({ ...f, options: { ...f.options, ...patch } });
  const gen = f.options.generic || EMPTY_GENERIC;
  const setGen = (patch) => opt({ generic: { ...gen, ...patch } });

  const submit = async () => {
    setBusy(true);
    try {
      const input = {
        name: f.name || t(kind.label),
        kind: f.kind,
        endpoint: needsEndpoint ? f.endpoint || DEFAULT_ENDPOINTS[f.kind] || null : null,
        model: f.model || null,
        options: { ...f.options, generic: isGeneric ? gen : null, timeoutSecs: Number(f.options.timeoutSecs) || null, maxOutputTokens: f.options.maxOutputTokens ? Number(f.options.maxOutputTokens) : null, contextWindow: f.options.contextWindow ? Number(f.options.contextWindow) : null, temperature: f.options.temperature === '' || f.options.temperature == null ? null : Number(f.options.temperature) },
        enabled: f.enabled,
        isDefault: f.isDefault,
        apiKey: apiKey || null,
      };
      await onSave(input);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      size="lg"
      title={initial ? t('Edit {name}', { name: initial.name }) : t('Add AI provider')}
      description={isCli ? t('Uses your existing CLI installation and login. DiffMind never reads or copies the CLI’s credentials.') : needsKey ? t('API keys are stored in your operating system’s credential store, never in the database or UI.') : t('Local inference servers are verified by endpoint address.')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>{t('Cancel')}</Button>
          <Button variant="primary" loading={busy} onClick={submit}>{initial ? t('Save') : t('Add provider')}</Button>
        </>
      }
    >
      <div className="grid grid-cols-2 gap-3">
        <Field label={t('Type')}>
          <Select value={f.kind} disabled={!!initial} onChange={(v) => setF({ ...f, kind: v, endpoint: '', options: { ...f.options, generic: v === 'generic_cli' ? EMPTY_GENERIC : null } })} options={PROVIDER_KINDS.map((k) => ({ value: k.value, label: t(k.label) }))} />
        </Field>
        <Field label={t('Display name')}>
          <Input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder={kind ? t(kind.label) : ''} />
        </Field>
        {needsEndpoint && (
          <Field label={t('Endpoint / base URL')} hint={['ollama', 'lm_studio', 'local_endpoint'].includes(f.kind) ? t('Only loopback addresses (localhost, 127.0.0.1, ::1) count as local inference.') : undefined}>
            <Input value={f.endpoint || ''} onChange={(e) => setF({ ...f, endpoint: e.target.value })} placeholder={DEFAULT_ENDPOINTS[f.kind] || 'https://…/v1'} />
          </Field>
        )}
        <Field label={t('Default model')} hint={isCli ? t('e.g. sonnet / opus (Claude), pro / flash (Gemini) or a full model name') : t('Use "Test" to fetch the list of available models')}>
          <Input value={f.model || ''} onChange={(e) => setF({ ...f, model: e.target.value })} placeholder={t('model name')} />
        </Field>
        {needsKey && (
          <Field label={initial?.hasCredential ? t('API key (leave empty to keep the stored key)') : t('API key')}>
            <Input type="password" autoComplete="off" value={apiKey} onChange={(e) => setApiKey(e.target.value)} placeholder={initial?.hasCredential ? '•••••••• stored in OS vault' : 'sk-…'} />
          </Field>
        )}
        {isCli && !isGeneric && (
          <Field label={t('Executable path (optional)')} hint={t('Leave empty to auto-detect on PATH')}>
            <Input value={f.options.executablePath || ''} onChange={(e) => opt({ executablePath: e.target.value || null })} placeholder={f.kind === 'claude_code' ? 'claude' : f.kind === 'gemini_cli' ? 'gemini' : 'codex'} />
          </Field>
        )}
        <Field label={t('Timeout (seconds)')}>
          <Input type="number" min={10} max={3600} value={f.options.timeoutSecs ?? ''} onChange={(e) => opt({ timeoutSecs: e.target.value })} />
        </Field>
        {!isCli && (
          <>
            <Field label={t('Max output tokens')}><Input type="number" value={f.options.maxOutputTokens ?? ''} onChange={(e) => opt({ maxOutputTokens: e.target.value })} placeholder="8192" /></Field>
            <Field label={t('Temperature (optional)')}><Input type="number" step={0.1} min={0} max={2} value={f.options.temperature ?? ''} onChange={(e) => opt({ temperature: e.target.value })} placeholder={t('provider default')} /></Field>
            {['openai', 'anthropic', 'openai_compatible'].includes(f.kind) && (
              <Checkbox
                label={t('Send reasoning effort (reasoning models only)')}
                checked={!!f.options.sendEffort}
                onChange={(v) => opt({ sendEffort: v })}
              />
            )}
          </>
        )}
        <Field label={t('Context window (tokens)')} hint={t('Used to split large diffs into chunks')}>
          <Input type="number" value={f.options.contextWindow ?? ''} onChange={(e) => opt({ contextWindow: e.target.value })} placeholder={['ollama', 'lm_studio', 'local_endpoint'].includes(f.kind) ? '8192' : '128000'} />
        </Field>
      </div>

      {isGeneric && (
        <div className="mt-4 space-y-3 rounded-lg border border-line p-3">
          <div className="text-xs font-semibold text-fg">{t('Custom CLI configuration')}</div>
          <p className="text-[11px] text-faint">{t('Executed directly without a shell. Arguments are passed as separate values. Placeholders:')} <code className="font-mono">{'{{MODEL}}'}</code>, <code className="font-mono">{'{{INPUT_FILE}}'}</code>.</p>
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('Executable')}><Input value={gen.executable} onChange={(e) => setGen({ executable: e.target.value })} placeholder="/usr/local/bin/my-agent" /></Field>
            <Field label={t('Working directory (optional)')} hint={t('Default: an empty temporary directory')}><Input value={gen.workingDirectory || ''} onChange={(e) => setGen({ workingDirectory: e.target.value || null })} /></Field>
            <Field label={t('Review arguments')} className="col-span-2"><TagInput value={gen.args} onChange={(v) => setGen({ args: v })} placeholder="--model, {{MODEL}}, --json" /></Field>
            <Field label={t('Version command arguments')}><TagInput value={gen.versionArgs} onChange={(v) => setGen({ versionArgs: v })} /></Field>
            <Field label={t('Auth status arguments (optional)')}><TagInput value={gen.authStatusArgs} onChange={(v) => setGen({ authStatusArgs: v })} /></Field>
            <Field label={t('Input strategy')}><Select value={gen.inputStrategy} onChange={(v) => setGen({ inputStrategy: v })} options={[{ value: 'stdin', label: t('Standard input') }, { value: 'file', label: 'Temporary input file ({{INPUT_FILE}})' }]} /></Field>
            <Field label={t('Output format')}><Select value={gen.outputFormat} onChange={(v) => setGen({ outputFormat: v })} options={[{ value: 'text', label: t('Text (contains JSON report)') }, { value: 'json', label: t('JSON envelope') }]} /></Field>
            {gen.outputFormat === 'json' && <Field label={t('JSON field holding the response')} hint={t('Dot path, e.g. result or data.text')}><Input value={gen.outputField || ''} onChange={(e) => setGen({ outputField: e.target.value || null })} /></Field>}
          </div>
          <div>
            <div className="mb-1 text-xs font-medium text-dim">{t('Environment variables (non-secret)')}</div>
            {gen.env.map(([k, v], i) => (
              <div key={i} className="mb-1 flex gap-2">
                <Input value={k} onChange={(e) => setGen({ env: gen.env.map((x, j) => (j === i ? [e.target.value, x[1]] : x)) })} placeholder={t('NAME')} className="font-mono" />
                <Input value={v} onChange={(e) => setGen({ env: gen.env.map((x, j) => (j === i ? [x[0], e.target.value] : x)) })} placeholder={t('value')} />
                <Button variant="ghost" icon={X} aria-label={t('Remove')} onClick={() => setGen({ env: gen.env.filter((_, j) => j !== i) })} />
              </div>
            ))}
            <Button size="sm" icon={Plus} onClick={() => setGen({ env: [...gen.env, ['', '']] })}>{t('Add variable')}</Button>
          </div>
          <div className="rounded-md border border-warn/30 bg-warn/10 p-2.5 text-xs text-warn">
            {t('DiffMind cannot verify that a custom CLI is read-only or where it sends data.')}
            <div className="mt-1.5 text-fg"><Checkbox checked={gen.remoteAcknowledged} onChange={(v) => setGen({ remoteAcknowledged: v })} label={t('I approve running this CLI for reviews')} /></div>
          </div>
        </div>
      )}

      {!isCli && (
        <div className="mt-4">
          <div className="mb-1 text-xs font-medium text-dim">{t('Custom HTTP headers (optional, non-secret)')}</div>
          {(f.options.customHeaders || []).map(([k, v], i) => (
            <div key={i} className="mb-1 flex gap-2">
              <Input value={k} onChange={(e) => opt({ customHeaders: f.options.customHeaders.map((x, j) => (j === i ? [e.target.value, x[1]] : x)) })} placeholder={t('Header-Name')} className="font-mono" />
              <Input value={v} onChange={(e) => opt({ customHeaders: f.options.customHeaders.map((x, j) => (j === i ? [x[0], e.target.value] : x)) })} placeholder={t('value')} />
              <Button variant="ghost" icon={X} aria-label={t('Remove')} onClick={() => opt({ customHeaders: f.options.customHeaders.filter((_, j) => j !== i) })} />
            </div>
          ))}
          <Button size="sm" icon={Plus} onClick={() => opt({ customHeaders: [...(f.options.customHeaders || []), ['', '']] })}>{t('Add header')}</Button>
        </div>
      )}

      <div className="mt-4 flex gap-6 border-t border-line pt-3">
        <Switch label={t('Enabled')} checked={f.enabled} onChange={(v) => setF({ ...f, enabled: v })} />
        <Switch label={t('Default provider')} checked={f.isDefault} onChange={(v) => setF({ ...f, isDefault: v })} />
      </div>
    </Modal>
  );
}
