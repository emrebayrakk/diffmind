import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { Bot, Plus, PlugZap, Pencil, Trash2, Terminal, Cloud, HardDrive, Layers, Search, CircleCheck, CircleX, Star, ShieldCheck, Copy } from 'lucide-react';
import { api } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, CardHeader, EmptyState, Field, Input, PageHeader, Select, Tabs, Textarea, Checkbox, Spinner, IconButton, TagInput } from '@/components/common/ui';
import { ConfirmDialog, Modal } from '@/components/common/Dialog';
import { LocalityBadge, kindIcon, kindLabel, PROVIDER_KINDS } from '@/components/common/domain';
import { ProviderForm } from './ProviderForm';
import { CATEGORIES, SEVERITIES, labelize } from '@/utils/format';
import { t } from '@/i18n';

function ProviderCard({ p, consented, onEdit, onDelete, onChanged }) {
  const [status, setStatus] = useState(null);
  const [testing, setTesting] = useState(false);
  const Icon = kindIcon(p.kind);
  const test = async () => {
    setTesting(true);
    const s = await attempt(() => api.testProvider(p.id), t('Test failed'));
    setTesting(false);
    if (s) setStatus(s);
  };
  return (
    <Card className="p-4">
      <div className="flex items-start gap-3">
        <div className="grid size-9 place-items-center rounded-lg border border-line bg-panel-2 text-accent">
          <Icon className="size-4" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-[13px] font-semibold text-fg">{p.name}</span>
            {p.isDefault && <Badge tone="accent" icon={Star}>{t('default')}</Badge>}
            {!p.enabled && <Badge>{t('disabled')}</Badge>}
          </div>
          <div className="mt-0.5 truncate text-[11px] text-faint">{kindLabel(p.kind)}{p.endpoint ? ` · ${p.endpoint}` : ''} · {t('model')} {p.model || t('default')}</div>
        </div>
        <IconButton icon={Pencil} label={t('Edit')} onClick={onEdit} />
        <IconButton icon={Trash2} label={t('Delete')} onClick={onDelete} />
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        <LocalityBadge locality={p.locality} kind={p.kind} />
        {['openai', 'anthropic', 'gemini', 'openai_compatible'].includes(p.kind) && <Badge tone={p.hasCredential ? 'ok' : 'warn'}>{p.hasCredential ? t('API key in OS vault') : 'no API key'}</Badge>}
        {p.locality !== 'local' && (
          <button
            onClick={async () => { await attempt(() => (consented ? api.revokeConsent(p.id) : api.grantConsent(p.id))); onChanged(); }}
            className="ml-auto"
          >
            <Badge tone={consented ? 'ok' : 'neutral'} icon={ShieldCheck}>{consented ? t('Remote consent granted · revoke') : t('Grant remote consent')}</Badge>
          </button>
        )}
      </div>
      {status && (
        <div className="mt-3 space-y-1 rounded-md border border-line bg-elev p-2.5 text-[11px]">
          <div className="flex items-center gap-1.5">
            {status.available ? <CircleCheck className="size-3.5 text-ok" /> : <CircleX className="size-3.5 text-danger" />}
            <span className="text-fg">{status.available ? t('Available') : t('Unavailable')}</span>
            {status.version && <span className="text-faint">· {status.version}</span>}
          </div>
          {status.executablePath && <div className="truncate font-mono text-faint">{status.executablePath}</div>}
          {status.authenticated != null && <div className={status.authenticated ? 'text-ok' : 'text-danger'}>{status.authenticated ? t('Authenticated') : t('Not authenticated')}{status.authDetail ? ` · ${status.authDetail}` : ''}</div>}
          {status.authenticated == null && status.authDetail && <div className="text-faint">{status.authDetail}</div>}
          {status.message && <div className="text-dim">{status.message}</div>}
          {status.models?.length > 0 && <div className="text-faint">{t('Models')}: {status.models.slice(0, 12).join(', ')}{status.models.length > 12 ? ` (+${status.models.length - 12})` : ''}</div>}
        </div>
      )}
      <div className="mt-3 flex justify-end">
        <Button size="sm" icon={PlugZap} loading={testing} onClick={test}>{t('Test connection')}</Button>
      </div>
    </Card>
  );
}

function ProvidersTab({ category }) {
  const { providers, refreshProviders, settings, refreshSettings } = useApp();
  const [form, setForm] = useState(null);
  const [del, setDel] = useState(null);
  const [detected, setDetected] = useState(null);
  const list = providers.filter((p) => PROVIDER_KINDS.find((k) => k.value === p.kind)?.category === category);
  const detect = async () => {
    setDetected('loading');
    setDetected((await attempt(() => api.detectCliAgents())) || []);
  };
  useEffect(() => {
    if (category === 'cli') detect();
  }, [category]);
  const defaultKind = { cli: 'claude_code', api: 'openai', local: 'ollama' }[category];
  return (
    <div className="space-y-4">
      {category === 'cli' && (
        <Card>
          <CardHeader title={t('Detected CLI agents')} description={t('Detection runs the documented --version command only. CLIs keep their own logins.')} actions={<Button size="sm" icon={Search} onClick={detect}>{t('Detect again')}</Button>} />
          <div className="grid grid-cols-3 gap-px bg-line">
            {detected === 'loading' || detected === null ? (
              <div className="col-span-3 grid place-items-center bg-panel py-6"><Spinner /></div>
            ) : (
              detected.map((d) => {
                const exists = providers.some((p) => p.kind === d.kind);
                return (
                  <div key={d.kind} className="flex items-center gap-3 bg-panel px-4 py-3">
                    <Terminal className="size-4 text-faint" />
                    <div className="min-w-0 flex-1">
                      <div className="text-[13px] text-fg">{kindLabel(d.kind)}</div>
                      <div className="truncate text-[11px] text-faint">{d.installed ? d.version || d.path : t('Not found on PATH')}</div>
                    </div>
                    {d.installed ? (
                      exists ? <Badge tone="ok">{t('Added')}</Badge> : <Button size="sm" icon={Plus} onClick={() => setForm({ kind: d.kind })}>{t('Add')}</Button>
                    ) : (
                      <Badge>{t('missing')}</Badge>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </Card>
      )}
      <div className="flex justify-end">
        <Button variant="primary" icon={Plus} onClick={() => setForm({ kind: defaultKind })}>{category === 'cli' ? t('Add CLI agent') : category === 'api' ? t('Add API provider') : t('Add local model server')}</Button>
      </div>
      {list.length === 0 ? (
        <Card><EmptyState icon={category === 'cli' ? Terminal : category === 'api' ? Cloud : HardDrive} title={t('Nothing configured')} description={category === 'local' ? t('Run Ollama or LM Studio locally for fully offline, private inference.') : t('Add a provider to start reviewing.')} /></Card>
      ) : (
        <div className="grid grid-cols-2 gap-3">
          {list.map((p) => (
            <ProviderCard key={p.id} p={p} consented={(settings?.remoteConsents || []).includes(p.id)} onEdit={() => setForm({ initial: p })} onDelete={() => setDel(p)} onChanged={refreshSettings} />
          ))}
        </div>
      )}
      <ProviderForm
        open={!!form}
        onClose={() => setForm(null)}
        initial={form?.initial}
        defaultKind={form?.kind}
        onSave={async (input) => {
          const r = await attempt(() => (form.initial ? api.updateProvider(form.initial.id, input) : api.createProvider(input)), t('Could not save provider'));
          if (!r) throw new Error('save failed');
          toast.success(form.initial ? t('Provider updated') : t('Provider added'));
          refreshProviders();
        }}
      />
      <ConfirmDialog open={!!del} onClose={() => setDel(null)} danger title={t('Delete provider?')} description={t('Delete {name}? Its API key is removed from the OS credential store.', { name: del?.name })} confirmLabel={t('Delete')} onConfirm={async () => { await api.deleteProvider(del.id); refreshProviders(); refreshSettings(); }} />
    </div>
  );
}

const EMPTY_PROFILE = { name: '', description: '', providerId: null, model: '', promptId: null, categories: [], minSeverity: 'low', minConfidence: 0.6, intensity: 'standard', contextScope: 'surrounding', excludedFiles: [], instructions: '', commentFormat: '' };

function ProfilesTab() {
  const { providers } = useApp();
  const [profiles, setProfiles] = useState([]);
  const [prompts, setPrompts] = useState([]);
  const [edit, setEdit] = useState(null);
  const [del, setDel] = useState(null);
  const load = () => api.listProfiles().then(setProfiles).catch(() => {});
  useEffect(() => {
    load();
    api.listPrompts().then(setPrompts).catch(() => {});
  }, []);
  const save = async () => {
    const { id, version, createdAt, updatedAt, ...input } = edit; // eslint-disable-line no-unused-vars
    const r = await attempt(() => api.saveProfile(id || null, { ...input, model: input.model || null, instructions: input.instructions || null, commentFormat: input.commentFormat || null }), t('Could not save profile'));
    if (r) { toast.success(t('Profile saved')); setEdit(null); load(); }
  };
  return (
    <div className="space-y-4">
      <div className="flex justify-end"><Button variant="primary" icon={Plus} onClick={() => setEdit({ ...EMPTY_PROFILE })}>{t('New profile')}</Button></div>
      {profiles.length === 0 ? (
        <Card><EmptyState icon={Layers} title={t('No review profiles')} description={t('Profiles bundle provider, model, prompt, categories and thresholds. Assign them to projects, branches, labels or file patterns.')} action={<Button size="sm" onClick={() => setEdit({ ...EMPTY_PROFILE, name: '.NET Backend Deep Review', intensity: 'deep', categories: ['bug', 'security', 'database', 'performance'], promptId: 'builtin-dotnet' })}>{t('Create “.NET Backend Deep Review”')}</Button>} /></Card>
      ) : (
        <div className="grid grid-cols-2 gap-3">
          {profiles.map((p) => (
            <Card key={p.id} className="p-4">
              <div className="flex items-start gap-2">
                <Layers className="mt-0.5 size-4 text-accent" />
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-semibold text-fg">{p.name} <span className="text-[11px] font-normal text-faint">v{p.version}</span></div>
                  <div className="text-xs text-faint">{p.description || t('No description')}</div>
                </div>
                <IconButton icon={Copy} label={t('Duplicate')} onClick={() => setEdit({ ...p, id: null, name: `${p.name} (${t('copy')})` })} />
                <IconButton icon={Pencil} label={t('Edit')} onClick={() => setEdit({ ...p, model: p.model || '', instructions: p.instructions || '', commentFormat: p.commentFormat || '' })} />
                <IconButton icon={Trash2} label={t('Delete')} onClick={() => setDel(p)} />
              </div>
              <div className="mt-3 flex flex-wrap gap-1">
                <Badge tone="blue">{providers.find((x) => x.id === p.providerId)?.name || t('default provider')}</Badge>
                {p.model && <Badge>{p.model}</Badge>}
                <Badge>{prompts.find((x) => x.id === p.promptId)?.name || t('default prompt')}</Badge>
                <Badge>{labelize(p.intensity)}</Badge>
                <Badge>≥ {p.minSeverity} · {Math.round(p.minConfidence * 100)}%</Badge>
              </div>
            </Card>
          ))}
        </div>
      )}
      <Modal open={!!edit} onClose={() => setEdit(null)} size="lg" title={edit?.id ? t('Edit review profile') : t('New review profile')} footer={<><Button variant="ghost" onClick={() => setEdit(null)}>{t('Cancel')}</Button><Button variant="primary" onClick={save}>{t('Save profile')}</Button></>}>
        {edit && (
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('Name')}><Input value={edit.name} onChange={(e) => setEdit({ ...edit, name: e.target.value })} /></Field>
            <Field label={t('Description')}><Input value={edit.description || ''} onChange={(e) => setEdit({ ...edit, description: e.target.value })} /></Field>
            <Field label={t('AI provider')}><Select value={edit.providerId} onChange={(v) => setEdit({ ...edit, providerId: v })} placeholder={t('global default')} options={providers.map((p) => ({ value: p.id, label: p.name }))} /></Field>
            <Field label={t('Model')}><Input value={edit.model} onChange={(e) => setEdit({ ...edit, model: e.target.value })} placeholder={t('provider default')} /></Field>
            <Field label={t('Prompt template')}><Select value={edit.promptId} onChange={(v) => setEdit({ ...edit, promptId: v })} placeholder={t('default prompt')} options={prompts.filter((p) => p.enabled).map((p) => ({ value: p.id, label: p.name }))} /></Field>
            <div className="grid grid-cols-2 gap-2">
              <Field label={t('Intensity')}><Select value={edit.intensity} onChange={(v) => setEdit({ ...edit, intensity: v })} options={['light', 'standard', 'deep'].map((x) => ({ value: x, label: labelize(x) }))} /></Field>
              <Field label={t('Context scope')}><Select value={edit.contextScope} onChange={(v) => setEdit({ ...edit, contextScope: v })} options={[{ value: 'diff_only', label: t('Diff only') }, { value: 'surrounding', label: t('Surrounding code') }, { value: 'full_file', label: t('Full file (if it fits)') }]} /></Field>
            </div>
            <Field label={t('Minimum severity')}><Select value={edit.minSeverity} onChange={(v) => setEdit({ ...edit, minSeverity: v })} options={SEVERITIES.map((s) => ({ value: s, label: labelize(s) }))} /></Field>
            <Field label={t('Minimum confidence: {n}%', { n: Math.round(edit.minConfidence * 100) })}><input type="range" min={0} max={1} step={0.05} value={edit.minConfidence} onChange={(e) => setEdit({ ...edit, minConfidence: Number(e.target.value) })} className="mt-2 w-full accent-[var(--accent)]" /></Field>
            <Field label={t('Review categories')} className="col-span-2">
              <div className="flex flex-wrap gap-x-4 gap-y-1">
                {CATEGORIES.map((c) => <Checkbox key={c} label={labelize(c)} checked={edit.categories.includes(c)} onChange={(v) => setEdit({ ...edit, categories: v ? [...edit.categories, c] : edit.categories.filter((x) => x !== c) })} />)}
              </div>
            </Field>
            <Field label={t('Excluded files')} className="col-span-2"><TagInput value={edit.excludedFiles} onChange={(v) => setEdit({ ...edit, excludedFiles: v })} /></Field>
            <Field label={t('Review instructions')} className="col-span-2" hint="Variables like {{PROJECT_NAME}} are supported. Cannot override safety rules or the output contract."><Textarea rows={4} value={edit.instructions} onChange={(e) => setEdit({ ...edit, instructions: e.target.value })} /></Field>
            <Field label={t('Comment format (optional markdown template)')} className="col-span-2" hint="{{SEVERITY}} {{TITLE}} {{DESCRIPTION}} {{IMPACT}} {{RECOMMENDATION}} {{CONFIDENCE}} {{CATEGORY}}"><Textarea rows={3} className="font-mono text-xs" value={edit.commentFormat} onChange={(e) => setEdit({ ...edit, commentFormat: e.target.value })} /></Field>
          </div>
        )}
      </Modal>
      <ConfirmDialog open={!!del} onClose={() => setDel(null)} danger title={t('Delete profile?')} description={t('Delete {name}? Projects using it fall back to their own settings and global defaults.', { name: del?.name })} confirmLabel={t('Delete')} onConfirm={async () => { await api.deleteProfile(del.id); load(); }} />
    </div>
  );
}

function ModelsTab() {
  const { providers } = useApp();
  const [pid, setPid] = useState(null);
  const [models, setModels] = useState(null);
  const [q, setQ] = useState('');
  const load = async (refresh) => {
    if (!pid) return;
    setModels('loading');
    setModels((await attempt(() => api.providerModels(pid, refresh), t('Could not fetch models'))) || []);
  };
  useEffect(() => { load(false); }, [pid]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <Card>
      <CardHeader title={t('Available models')} description={t('Fetched from the provider where supported, cached locally.')} actions={<Button size="sm" disabled={!pid} onClick={() => load(true)}>{t('Refresh')}</Button>} />
      <div className="space-y-3 p-4">
        <div className="flex gap-2">
          <Select className="w-72" value={pid} onChange={setPid} placeholder={t('Choose provider…')} options={providers.map((p) => ({ value: p.id, label: p.name }))} />
          <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('Filter models…')} />
        </div>
        {models === 'loading' ? <Spinner /> : Array.isArray(models) && (
          models.length === 0 ? <p className="text-xs text-faint">{t('No models reported. You can still type any model name in project or profile settings.')}</p> : (
            <div className="grid grid-cols-3 gap-1.5">
              {models.filter((m) => m.toLowerCase().includes(q.toLowerCase())).map((m) => <div key={m} className="truncate rounded border border-line bg-elev px-2 py-1 font-mono text-[11px] text-dim">{m}</div>)}
            </div>
          )
        )}
      </div>
    </Card>
  );
}

export function AiManagement() {
  const [params, setParams] = useSearchParams();
  const tab = params.get('tab') || 'cli';
  return (
    <div>
      <PageHeader icon={Bot} title={t('AI management')} description={t('Connect your own AI tools. Provider and model are selected independently per project.')} />
      <div className="px-6 pt-2">
        <Tabs value={tab} onChange={(v) => setParams({ tab: v })} tabs={[{ value: 'cli', label: t('CLI agents'), icon: Terminal }, { value: 'api', label: t('API providers'), icon: Cloud }, { value: 'local', label: t('Local models'), icon: HardDrive }, { value: 'models', label: t('Models') }, { value: 'profiles', label: t('Review profiles'), icon: Layers }]} />
      </div>
      <div className="p-6">
        {['cli', 'api', 'local'].includes(tab) && <ProvidersTab key={tab} category={tab} />}
        {tab === 'models' && <ModelsTab />}
        {tab === 'profiles' && <ProfilesTab />}
      </div>
    </div>
  );
}
