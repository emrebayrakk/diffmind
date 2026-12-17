import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { Settings, Plus, PlugZap, Pencil, Trash2, KeyRound, ShieldCheck, Lock, HardDrive, Download, Upload, Database, ScrollText, Server, RefreshCw, Shield } from 'lucide-react';
import { enable as enableAutostart, disable as disableAutostart, isEnabled as autostartEnabled } from '@tauri-apps/plugin-autostart';
import { api } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, CardHeader, EmptyState, Field, Input, PageHeader, Select, Switch, Tabs, Textarea, IconButton } from '@/components/common/ui';
import { ConfirmDialog, Modal } from '@/components/common/Dialog';
import { PlatformBadge, LocalityBadge } from '@/components/common/domain';
import { downloadText, timeAgo, labelize, enumLabel } from '@/utils/format';
import { t, LANGUAGES } from '@/i18n';

function GeneralTab() {
  const { settings, saveSettings, theme, setTheme } = useApp();
  const [autostart, setAutostart] = useState(false);
  useEffect(() => {
    autostartEnabled().then(setAutostart).catch(() => {});
  }, []);
  const save = (patch) => attempt(() => saveSettings(patch), t('Could not save settings'));
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Language & appearance')} />
        <div className="space-y-3 p-4">
          <Field label={t('Language')} hint={t('Used for the interface and, by default, for AI review output and comments published to pull/merge requests. Projects can override the review language.')}>
            <Select value={settings.language || 'tr'} onChange={(v) => save({ language: v || 'tr' })} options={LANGUAGES} />
          </Field>
          <Field label={t('Theme')}><Select value={theme} onChange={(v) => setTheme(v)} options={[{ value: 'dark', label: t('Dark') }, { value: 'light', label: t('Light') }]} /></Field>
          <div className="text-[11px] text-faint">{t('Shortcuts: Ctrl+K go to · Ctrl+1…8 sections · in reviews j/k navigate, a approve, r reject, i ignore.')}</div>
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Background & startup')} description={t('Automation only runs while the DiffMind process is running.')} />
        <div className="space-y-2 p-4">
          <Switch label={t('Keep running in the system tray when the window is closed')} description={t('Polling and queued reviews continue while the window is hidden. Quit from the tray menu.')} checked={settings.runInBackground} onChange={(v) => save({ runInBackground: v })} />
          <Switch
            label={t('Launch at login (hidden, in tray)')}
            checked={autostart}
            onChange={async (v) => {
              await attempt(async () => { v ? await enableAutostart() : await disableAutostart(); await save({ launchAtStartup: v }); });
              setAutostart(await autostartEnabled().catch(() => v));
            }}
          />
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Review engine')} />
        <div className="grid grid-cols-2 gap-3 p-4">
          <Field label={t('Global max concurrent reviews')} hint={t('Projects also have their own limit')}><Input type="number" min={1} max={16} value={settings.globalMaxConcurrent} onChange={(e) => save({ globalMaxConcurrent: Math.min(16, Math.max(1, Number(e.target.value) || 1)) })} /></Field>
          <Field label={t('Max chunks per review')} hint={t('Large diffs beyond this are reported as partially analyzed')}><Input type="number" min={1} max={50} value={settings.maxChunksPerReview} onChange={(e) => save({ maxChunksPerReview: Math.max(1, Number(e.target.value) || 1) })} /></Field>
          <Field label={t('Default polling interval (minutes)')}><Input type="number" min={1} value={settings.defaultPollIntervalMinutes} onChange={(e) => save({ defaultPollIntervalMinutes: Math.max(1, Number(e.target.value) || 1) })} /></Field>
        </div>
      </Card>
    </div>
  );
}

function ConnectionsTab() {
  const { connections, refreshConnections } = useApp();
  const [form, setForm] = useState(null);
  const [del, setDel] = useState(null);
  const [testing, setTesting] = useState(null);
  const [results, setResults] = useState({});
  const save = async () => {
    const input = { platform: form.platform, name: form.name || (form.platform === 'github' ? 'GitHub' : 'GitLab'), baseUrl: form.baseUrl || null, token: form.token || null };
    const r = await attempt(() => (form.id ? api.updateConnection(form.id, input) : api.createConnection(input)), t('Could not save connection'));
    if (r) {
      toast.success(form.id ? t('Connection updated') : t('Connection added'), t('Token stored in your OS credential store.'));
      setForm(null);
      await refreshConnections();
      test(r.id);
    }
  };
  const test = async (id) => {
    setTesting(id);
    const s = await attempt(() => api.testConnection(id), t('Connection test failed'));
    setTesting(null);
    if (s) setResults((r) => ({ ...r, [id]: s }));
    refreshConnections();
  };
  return (
    <div className="space-y-4">
      <div className="flex justify-end gap-2">
        <Button icon={Plus} onClick={() => setForm({ platform: 'gitlab', name: '', baseUrl: 'https://gitlab.com', token: '' })}>{t('Add GitLab')}</Button>
        <Button variant="primary" icon={Plus} onClick={() => setForm({ platform: 'github', name: '', baseUrl: 'https://github.com', token: '' })}>{t('Add GitHub')}</Button>
      </div>
      {connections.length === 0 ? (
        <Card><EmptyState icon={Server} title={t('No connections')} description={t('Connect GitHub.com, GitHub Enterprise Server, GitLab.com or a self-managed GitLab with a personal access token.')} /></Card>
      ) : (
        <div className="grid grid-cols-2 gap-3">
          {connections.map((c) => {
            const r = results[c.id];
            return (
              <Card key={c.id} className="p-4">
                <div className="flex items-start gap-2">
                  <PlatformBadge platform={c.platform} />
                  <div className="min-w-0 flex-1">
                    <div className="text-[13px] font-semibold text-fg">{c.name}</div>
                    <div className="truncate text-[11px] text-faint">{c.baseUrl}</div>
                  </div>
                  <IconButton icon={Pencil} label={t('Edit / replace token')} onClick={() => setForm({ ...c, token: '' })} />
                  <IconButton icon={Trash2} label={t('Delete')} onClick={() => setDel(c)} />
                </div>
                <div className="mt-3 flex flex-wrap items-center gap-1.5">
                  <Badge tone={c.status === 'connected' ? 'ok' : c.status.startsWith('error') ? 'danger' : 'neutral'}>{enumLabel(c.status)}</Badge>
                  <Badge tone={c.hasCredential ? 'ok' : 'danger'} icon={KeyRound}>{c.hasCredential ? t('token in OS vault') : t('token missing')}</Badge>
                  {c.username && <Badge>@{c.username}</Badge>}
                </div>
                {r && (
                  <div className="mt-2 text-[11px] text-faint">
                    {r.displayName && <span className="text-fg">{r.displayName} · </span>}
                    {r.serverVersion && <>{t('server')} {r.serverVersion} · </>}
                    {r.scopes?.length ? <>{t('scopes')}: {r.scopes.join(', ')}</> : t('fine-grained token (scopes not reported)')}
                  </div>
                )}
                <div className="mt-3 flex justify-end"><Button size="sm" icon={PlugZap} loading={testing === c.id} onClick={() => test(c.id)}>{t('Test connection')}</Button></div>
              </Card>
            );
          })}
        </div>
      )}
      <Card className="p-4 text-xs leading-relaxed text-dim">
        <div className="mb-1 font-medium text-fg">{t('Required token permissions')}</div>
        <p><b>GitHub</b> — {t('Fine-grained PAT, per repository: Metadata (read), Contents (read), Pull requests (read & write; write is only needed to publish comments). Classic tokens: repo scope.')}</p>
        <p className="mt-1"><b>GitLab</b> — {t('read_api scope to review only; api scope to publish discussions and notes.')}</p>
      </Card>
      <Modal
        open={!!form}
        onClose={() => setForm(null)}
        title={form?.id ? t('Edit {name}', { name: form.name }) : t('Add {platform} connection', { platform: form?.platform === 'github' ? 'GitHub' : 'GitLab' })}
        description={t('The token is sent directly to the Rust core and stored in your OS credential store. It is never shown again.')}
        footer={<><Button variant="ghost" onClick={() => setForm(null)}>{t('Cancel')}</Button><Button variant="primary" onClick={save}>{form?.id ? t('Save') : t('Add & test')}</Button></>}
      >
        {form && (
          <div className="space-y-3">
            <Field label={t('Name')}><Input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} placeholder={form.platform === 'github' ? 'GitHub' : t('Company GitLab')} /></Field>
            <Field label={t('Server URL')} hint={form.platform === 'github' ? 'https://github.com or your GitHub Enterprise Server URL' : 'https://gitlab.com or your self-managed GitLab URL'}>
              <Input value={form.baseUrl} onChange={(e) => setForm({ ...form, baseUrl: e.target.value })} />
            </Field>
            <Field label={form.id ? t('Replace token (leave empty to keep the current one)') : t('Personal access token')}>
              <Input type="password" autoComplete="off" value={form.token} onChange={(e) => setForm({ ...form, token: e.target.value })} placeholder={form.platform === 'github' ? 'github_pat_…' : 'glpat-…'} />
            </Field>
          </div>
        )}
      </Modal>
      <ConfirmDialog open={!!del} onClose={() => setDel(null)} danger title={t('Delete connection?')} description={t('Delete {name}? Its token is removed from the OS vault and all projects imported through it are removed from DiffMind.', { name: del?.name })} confirmLabel={t('Delete')} onConfirm={async () => { await api.deleteConnection(del.id); refreshConnections(); useApp.getState().refreshProjects(); }} />
    </div>
  );
}

function PrivacyTab() {
  const { settings, saveSettings, providers, refreshSettings } = useApp();
  const strict = settings.privacyMode === 'strict_local';
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Inference privacy mode')} description={t('DiffMind has no backend and no telemetry. This controls which AI providers may receive code.')} />
        <div className="space-y-2 p-4">
          {[
            ['standard', t('Standard'), t('Local models, local CLI accounts and remote APIs are allowed. Remote providers require your explicit consent before any code is sent.')],
            ['strict_local', t('Strict Local Inference'), t('Only loopback-verified local inference engines (e.g. Ollama, LM Studio on localhost) may be used. Remote APIs and CLI agents are blocked; there is no fallback.')],
          ].map(([v, title, desc]) => (
            <label key={v} className={`flex cursor-pointer gap-3 rounded-md border p-3 ${settings.privacyMode === v ? 'border-accent-2 bg-accent-2/5' : 'border-line hover:border-line-strong'}`}>
              <input type="radio" checked={settings.privacyMode === v} onChange={() => attempt(() => saveSettings({ privacyMode: v }))} className="mt-1 accent-[var(--accent-2)]" />
              <span>
                <span className="block text-[13px] font-medium text-fg">{title}</span>
                <span className="mt-0.5 block text-xs text-faint">{desc}</span>
              </span>
            </label>
          ))}
          <p className="pt-1 text-[11px] text-faint">{t('GitHub/GitLab communication is always required to synchronize repositories: repository data is exchanged with the hosting platform you selected, and approved comments are sent to it.')}</p>
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Remote data-processing consent')} description={t('Per provider. Revoking blocks further reviews with that provider.')} />
        <div className="divide-y divide-line">
          {providers.length === 0 && <div className="px-4 py-5 text-xs text-faint">{t('No providers configured.')}</div>}
          {providers.map((p) => {
            const consented = settings.remoteConsents.includes(p.id);
            return (
              <div key={p.id} className="flex items-center gap-2 px-4 py-2.5 text-[13px]">
                <span className="flex-1 truncate text-fg">{p.name}</span>
                <LocalityBadge locality={p.locality} kind={p.kind} />
                {p.locality === 'local' ? (
                  <Badge tone="ok">{t('not needed')}</Badge>
                ) : (
                  <Button size="sm" variant={consented ? 'secondary' : 'primary'} disabled={strict} onClick={async () => { await attempt(() => (consented ? api.revokeConsent(p.id) : api.grantConsent(p.id))); refreshSettings(); }}>
                    {consented ? t('Revoke') : t('Grant')}
                  </Button>
                )}
              </div>
            );
          })}
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Logging')} />
        <div className="p-4">
          <Switch label={t('Never log source code or prompts')} description={t('Always on. Logs contain lifecycle events only; tokens and keys are redacted.')} checked disabled onChange={() => {}} />
        </div>
      </Card>
    </div>
  );
}

function StorageTab() {
  const { settings, saveSettings } = useApp();
  const [info, setInfo] = useState(null);
  const [confirmAll, setConfirmAll] = useState(false);
  const [confirmHistory, setConfirmHistory] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState('');
  useEffect(() => {
    api.appInfo().then(setInfo).catch(() => {});
  }, []);
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Local data')} />
        <div className="space-y-3 p-4 text-[13px]">
          <div><div className="text-xs text-faint">{t('Data directory (SQLite database)')}</div><div className="mt-0.5 break-all font-mono text-xs text-fg">{info?.dataDir}</div></div>
          <div><div className="text-xs text-faint">{t('Log directory')}</div><div className="mt-0.5 break-all font-mono text-xs text-fg">{info?.logDir}</div></div>
          <Switch label={t('Cache diffs locally for review history')} description={t('Lets you reopen past reviews with their diff. Turn off to keep no source code on disk.')} checked={settings.cacheSourceCode} onChange={(v) => attempt(() => saveSettings({ cacheSourceCode: v }))} />
          <div className="flex flex-wrap gap-2 pt-1">
            <Button icon={Database} onClick={async () => { await attempt(() => api.clearSourceCache()); toast.success(t('Cached source code cleared')); }}>{t('Clear cached source code')}</Button>
            <Button icon={Trash2} onClick={() => setConfirmHistory(true)}>{t('Delete review history')}</Button>
          </div>
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Configuration')} description={t('Exports never contain tokens, API keys or consents.')} />
        <div className="flex flex-wrap gap-2 p-4">
          <Button icon={Download} onClick={async () => { const txt = await attempt(() => api.exportConfig()); if (txt) downloadText('diffmind-config.json', txt); }}>{t('Export configuration')}</Button>
          <Button icon={Upload} onClick={() => setImportOpen(true)}>{t('Import configuration')}</Button>
        </div>
      </Card>
      <Card className="col-span-2 border-danger/30">
        <CardHeader title={t('Danger zone')} />
        <div className="flex items-center justify-between p-4">
          <div className="text-[13px]">
            <div className="text-fg">{t('Delete all local application data')}</div>
            <div className="text-xs text-faint">{t('Removes every project, setting, prompt, review and every token/API key DiffMind stored in the OS credential store.')}</div>
          </div>
          <Button variant="danger" icon={Trash2} onClick={() => setConfirmAll(true)}>{t('Delete everything')}</Button>
        </div>
      </Card>
      <ConfirmDialog open={confirmHistory} onClose={() => setConfirmHistory(false)} danger title={t('Delete all review history?')} description={t('Reviews, findings and finished jobs for all projects are deleted. Configuration is kept.')} confirmLabel={t('Delete history')} onConfirm={async () => { await attempt(() => api.clearHistory(null)); toast.success(t('Review history deleted')); }} />
      <ConfirmDialog open={confirmAll} onClose={() => setConfirmAll(false)} danger title={t('Delete all local data?')} typeToConfirm="DELETE" description={t('This cannot be undone.')} confirmLabel={t('Delete everything')} onConfirm={async (typed) => { await attempt(() => api.deleteAllData(typed)); toast.success(t('All local data deleted')); await useApp.getState().bootstrap(); }} />
      <Modal open={importOpen} onClose={() => setImportOpen(false)} title={t('Import configuration')} description={t('Imports prompts, profiles and settings of matching projects. Automatic publishing is reset to manual.')} footer={<><Button variant="ghost" onClick={() => setImportOpen(false)}>{t('Cancel')}</Button><Button variant="primary" onClick={async () => { const r = await attempt(() => api.importConfig(importText), t('Import failed')); if (r) { toast.success(t('Imported'), t('{a} prompts · {b} profiles · {c} projects', { a: r.prompts, b: r.profiles, c: r.projects })); setImportOpen(false); setImportText(''); } }}>{t('Import')}</Button></>}>
        <Textarea rows={12} value={importText} onChange={(e) => setImportText(e.target.value)} className="font-mono text-[11px]" placeholder='{"format":"diffmind-config/1", …}' />
      </Modal>
    </div>
  );
}

function SecurityTab() {
  const items = [
    [Lock, t('Credentials'), t('GitHub/GitLab tokens and API keys are stored only in the OS credential store (Windows Credential Manager, macOS Keychain, Secret Service). The UI never receives them.')],
    [Shield, t('Read-only AI execution'), t('CLI agents run without a shell in an empty temporary folder with tools and MCP servers disabled (Codex: read-only sandbox). Repository code is never executed and files are never modified.')],
    [ShieldCheck, t('Untrusted inputs'), t('Repository content (including AGENTS.md, CLAUDE.md, GEMINI.md) is wrapped as untrusted data and cannot override DiffMind’s instructions. AI output is parsed strictly and validated against the real diff.')],
    [HardDrive, t('Publishing safeguards'), t('Default publishing is manual. Comments are posted as COMMENT only — never approve, request changes or merge. Head SHA is re-checked before publishing; duplicates are prevented; every attempt is audited.')],
    [Server, t('Network boundaries'), t('No DiffMind backend or telemetry. The frontend cannot make network requests (CSP); all GitHub/GitLab/AI traffic goes through the Rust core.')],
  ];
  return (
    <div className="grid grid-cols-2 gap-3">
      {items.map(([Icon, title, text]) => (
        <Card key={title} className="flex gap-3 p-4">
          <Icon className="mt-0.5 size-4 shrink-0 text-accent" />
          <div><div className="text-[13px] font-semibold text-fg">{title}</div><p className="mt-1 text-xs leading-relaxed text-dim">{text}</p></div>
        </Card>
      ))}
    </div>
  );
}

function LogsTab() {
  const [logs, setLogs] = useState([]);
  const [audit, setAudit] = useState([]);
  const load = () => {
    api.readLogs(400).then(setLogs).catch(() => {});
    api.auditLog(null, 200).then(setAudit).catch(() => {});
  };
  useEffect(load, []);
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Application log (sanitized)')} actions={<Button size="sm" icon={RefreshCw} onClick={load}>{t('Refresh')}</Button>} />
        <div className="h-[60vh] overflow-auto p-3 font-mono text-[10.5px] leading-relaxed text-dim">
          {logs.length === 0 && <span className="text-faint">{t('No log entries.')}</span>}
          {logs.map((l, i) => {
            let txt = l;
            try {
              const j = JSON.parse(l);
              txt = `${j.timestamp?.slice(11, 19) || ''} ${j.level} ${j.fields?.message || ''} ${Object.entries(j.fields || {}).filter(([k]) => k !== 'message').map(([k, v]) => `${k}=${v}`).join(' ')}`;
            } catch { /* plain line */ }
            return <div key={i} className={txt.includes('WARN') || txt.includes('ERROR') ? 'text-warn' : ''}>{txt}</div>;
          })}
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Audit history')} />
        <div className="h-[60vh] divide-y divide-line overflow-auto">
          {audit.map((a) => (
            <div key={a.id} className="px-4 py-2 text-xs">
              <div className="flex justify-between"><span className="text-fg">{labelize(a.action.replace(/\./g, ' · '))}</span><span className="text-faint">{timeAgo(a.ts)}</span></div>
              <div className="mt-0.5 truncate font-mono text-[10px] text-faint">{JSON.stringify(a.detail)}</div>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}

export function SettingsPage() {
  const [params, setParams] = useSearchParams();
  const tab = params.get('tab') || 'general';
  const { settings } = useApp();
  if (!settings) return null;
  return (
    <div>
      <PageHeader icon={Settings} title={t('Settings')} description={t('Everything is stored locally on this computer.')} />
      <div className="px-6 pt-2">
        <Tabs value={tab} onChange={(v) => setParams({ tab: v })} tabs={[{ value: 'general', label: t('General') }, { value: 'connections', label: t('Connections') }, { value: 'privacy', label: t('Privacy') }, { value: 'storage', label: t('Storage') }, { value: 'security', label: t('Security') }, { value: 'logs', label: t('Logs & audit'), icon: ScrollText }]} />
      </div>
      <div className="p-6">
        {tab === 'general' && <GeneralTab />}
        {tab === 'connections' && <ConnectionsTab />}
        {tab === 'privacy' && <PrivacyTab />}
        {tab === 'storage' && <StorageTab />}
        {tab === 'security' && <SecurityTab />}
        {tab === 'logs' && <LogsTab />}
      </div>
    </div>
  );
}
