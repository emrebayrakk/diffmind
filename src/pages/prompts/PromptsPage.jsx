import { useEffect, useMemo, useState } from 'react';
import { ScrollText, Plus, Copy, Trash2, Star, Eye, Save, Download, Upload, History, Lock, Search } from 'lucide-react';
import { api } from '@/services/api';
import { attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, EmptyState, Field, Input, PageHeader, Switch, Tabs, Textarea, TagInput, Checkbox, Select } from '@/components/common/ui';
import { ConfirmDialog, Modal } from '@/components/common/Dialog';
import { CATEGORIES, labelize, downloadText, timeAgo, cn } from '@/utils/format';
import { t } from '@/i18n';

const VARIABLES = ['PROJECT_NAME', 'PROJECT_DESCRIPTION', 'PLATFORM', 'REQUEST_TITLE', 'REQUEST_DESCRIPTION', 'SOURCE_BRANCH', 'TARGET_BRANCH', 'CHANGED_FILES', 'DIFF_CONTENT', 'PROGRAMMING_LANGUAGES', 'REVIEW_PROFILE', 'REVIEW_FOCUS'];

function PreviewModal({ open, onClose, content, promptId }) {
  const [p, setP] = useState(null);
  const [profiles, setProfiles] = useState([]);
  const [profileId, setProfileId] = useState(null);
  const [tab, setTab] = useState('layers');
  useEffect(() => {
    if (open) api.listProfiles().then(setProfiles).catch(() => {});
  }, [open]);
  useEffect(() => {
    if (!open) return;
    api.previewPrompt({ content: content ?? null, promptId: content == null ? promptId : null, profileId }).then(setP).catch((e) => toast.error(t('Preview failed'), e));
  }, [open, content, promptId, profileId]);
  return (
    <Modal open={open} onClose={onClose} size="xl" title={t('Prompt preview')} description={t('The exact layered prompt DiffMind sends, using sample request data. Layers 1 and the output contract are immutable.')}>
      <div className="mb-3 flex items-center gap-2">
        <Select className="w-72" value={profileId} onChange={setProfileId} placeholder={t('No review profile')} options={profiles.map((x) => ({ value: x.id, label: x.name }))} />
        <Tabs value={tab} onChange={setTab} tabs={[{ value: 'layers', label: t('Layers') }, { value: 'system', label: t('System message') }, { value: 'user', label: t('User message') }]} />
      </div>
      {!p ? null : tab === 'layers' ? (
        <div className="space-y-2">
          {p.layers.map(([label, text]) => (
            <div key={label} className="rounded-md border border-line">
              <div className="flex items-center gap-2 border-b border-line bg-panel-2 px-3 py-1.5 text-xs font-medium text-fg">
                {(label.includes('immutable') || label.includes('untrusted')) && <Lock className="size-3 text-faint" />}
                {label}
              </div>
              <pre className="max-h-56 overflow-y-auto whitespace-pre-wrap p-3 font-mono text-[11px] leading-relaxed text-dim">{text}</pre>
            </div>
          ))}
        </div>
      ) : (
        <pre className="max-h-[60vh] overflow-y-auto whitespace-pre-wrap rounded-md border border-line bg-elev p-3 font-mono text-[11px] leading-relaxed text-dim">{tab === 'system' ? p.system : p.user}</pre>
      )}
    </Modal>
  );
}

export function PromptsPage() {
  const [prompts, setPrompts] = useState([]);
  const [selId, setSelId] = useState(null);
  const [draft, setDraft] = useState(null);
  const [versions, setVersions] = useState([]);
  const [filter, setFilter] = useState('all');
  const [q, setQ] = useState('');
  const [preview, setPreview] = useState(false);
  const [del, setDel] = useState(null);
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState('');

  const load = async (select) => {
    const list = await api.listPrompts();
    setPrompts(list);
    const id = select || selId || list[0]?.id;
    if (id) pick(list.find((p) => p.id === id) || list[0]);
  };
  const pick = (p) => {
    if (!p) return;
    setSelId(p.id);
    setDraft({ ...p });
    api.promptVersions(p.id).then(setVersions).catch(() => setVersions([]));
  };
  useEffect(() => { load(); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const sel = prompts.find((p) => p.id === selId);
  const dirty = sel && draft && JSON.stringify({ ...sel }) !== JSON.stringify(draft);
  const list = useMemo(() => prompts.filter((p) => (filter === 'all' || (filter === 'system' ? p.builtin : !p.builtin)) && p.name.toLowerCase().includes(q.toLowerCase())), [prompts, filter, q]);

  const save = async () => {
    const input = { name: draft.name, description: draft.description, content: draft.content, languageFilters: draft.languageFilters, categories: draft.categories, severityFilters: draft.severityFilters, enabled: draft.enabled };
    const r = await attempt(() => api.updatePrompt(draft.id, input), t('Could not save prompt'));
    if (r) { toast.success(t('Prompt saved'), r.version !== sel.version ? t('New version v{n}', { n: r.version }) : undefined); load(r.id); }
  };
  const create = async () => {
    const r = await attempt(() => api.createPrompt({ name: t('New custom prompt'), description: '', content: t('Review {{PROJECT_NAME}} with focus on {{REVIEW_FOCUS}}.') + '\n', languageFilters: [], categories: [], severityFilters: [], enabled: true }));
    if (r) load(r.id);
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        icon={ScrollText}
        title={t('Prompt management')}
        description={t('System prompts, custom prompts and the prompt library. Every edit creates a new version.')}
        actions={
          <>
            <Button icon={Upload} onClick={() => setImportOpen(true)}>{t('Import')}</Button>
            <Button icon={Download} onClick={async () => { const txt = await attempt(() => api.exportPrompts(null)); if (txt) downloadText('diffmind-prompts.json', txt); }}>{t('Export custom')}</Button>
            <Button variant="primary" icon={Plus} onClick={create}>{t('New prompt')}</Button>
          </>
        }
      />
      <div className="flex min-h-0 flex-1">
        <aside className="flex w-[300px] shrink-0 flex-col border-r border-line">
          <div className="space-y-2 border-b border-line p-3">
            <div className="relative">
              <Search className="absolute left-2.5 top-2 size-4 text-faint" />
              <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('Search prompts…')} className="pl-8" />
            </div>
            <div className="flex gap-1">
              {[['all', t('All')], ['system', t('Library')], ['custom', t('Custom')]].map(([v, l]) => (
                <button key={v} onClick={() => setFilter(v)} className={cn('h-6 rounded px-2 text-[11px]', filter === v ? 'bg-panel-2 text-fg' : 'text-faint hover:text-dim')}>{l}</button>
              ))}
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">
            {list.map((p) => (
              <button key={p.id} onClick={() => pick(p)} className={cn('block w-full border-b border-line px-3 py-2.5 text-left', p.id === selId ? 'bg-panel-2' : 'hover:bg-panel')}>
                <div className="flex items-center gap-1.5">
                  {p.builtin && <Lock className="size-3 text-faint" />}
                  <span className={cn('truncate text-[13px]', p.enabled ? 'text-fg' : 'text-faint line-through')}>{p.name}</span>
                  {p.isDefault && <Star className="size-3 fill-warn text-warn" />}
                  <span className="ml-auto text-[10px] text-faint">v{p.version}</span>
                </div>
                <div className="mt-0.5 truncate text-[11px] text-faint">{p.description}</div>
              </button>
            ))}
          </div>
        </aside>
        <section className="min-w-0 flex-1 overflow-y-auto p-6">
          {!draft ? (
            <EmptyState icon={ScrollText} title={t('Select a prompt')} />
          ) : (
            <div className="grid grid-cols-[1fr_280px] gap-5">
              <div className="space-y-3">
                <div className="flex items-center gap-2">
                  <Input value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} className="h-9 text-sm font-semibold" />
                  {draft.builtin && <Badge icon={Lock}>{t('built-in')}</Badge>}
                </div>
                <Input value={draft.description || ''} onChange={(e) => setDraft({ ...draft, description: e.target.value })} placeholder={t('Description')} />
                <Textarea
                  rows={18}
                  value={draft.content}
                  readOnly={draft.builtin}
                  onChange={(e) => setDraft({ ...draft, content: e.target.value })}
                  className={cn('font-mono text-[12px] leading-relaxed', draft.builtin && 'opacity-80')}
                />
                {draft.builtin && <p className="text-[11px] text-faint">{t('Built-in prompts are read-only. Duplicate to customize.')}</p>}
                <p className="text-[11px] text-faint">{t('Custom prompts are layered after the immutable safety rules and before the untrusted request context. They cannot disable validation or publishing approval.')}</p>
                <div className="flex gap-2">
                  <Button variant="primary" icon={Save} disabled={!dirty} onClick={save}>{t('Save')}</Button>
                  <Button icon={Eye} onClick={() => setPreview(true)}>{t('Preview')}</Button>
                  <Button icon={Copy} onClick={async () => { const r = await attempt(() => api.duplicatePrompt(draft.id)); if (r) load(r.id); }}>{t('Duplicate')}</Button>
                  <Button icon={Star} disabled={draft.isDefault} onClick={async () => { await attempt(() => api.setDefaultPrompt(draft.id)); load(draft.id); }}>{draft.isDefault ? t('Default') : t('Set as default')}</Button>
                  {!draft.builtin && <Button variant="danger" icon={Trash2} onClick={() => setDel(draft)}>{t('Delete')}</Button>}
                </div>
              </div>
              <div className="space-y-4">
                <Card className="space-y-3 p-3">
                  <Switch label={t('Enabled')} checked={draft.enabled} onChange={async (v) => { await attempt(() => api.setPromptEnabled(draft.id, v)); load(draft.id); }} />
                  <Field label={t('Language filters')}><TagInput value={draft.languageFilters} onChange={(v) => setDraft({ ...draft, languageFilters: v })} placeholder={t('csharp, javascript')} /></Field>
                  <Field label={t('Review categories')}>
                    <div className="flex flex-wrap gap-x-3 gap-y-1">
                      {CATEGORIES.map((c) => <Checkbox key={c} label={<span className="text-xs">{labelize(c)}</span>} checked={draft.categories.includes(c)} onChange={(v) => setDraft({ ...draft, categories: v ? [...draft.categories, c] : draft.categories.filter((x) => x !== c) })} />)}
                    </div>
                  </Field>
                </Card>
                <Card className="p-3">
                  <div className="mb-2 text-xs font-medium text-dim">{t('Variables')}</div>
                  <div className="flex flex-wrap gap-1">
                    {VARIABLES.map((v) => (
                      <button key={v} disabled={draft.builtin} onClick={() => setDraft({ ...draft, content: `${draft.content}{{${v}}}` })} className="rounded border border-line bg-elev px-1.5 py-0.5 font-mono text-[10px] text-dim hover:text-fg disabled:opacity-50">{`{{${v}}}`}</button>
                    ))}
                  </div>
                </Card>
                <Card className="p-3">
                  <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-dim"><History className="size-3.5" /> {t('Versions')}</div>
                  <div className="max-h-56 space-y-1 overflow-y-auto">
                    {versions.map((v) => (
                      <div key={v.version} className="flex items-center justify-between text-[11px]">
                        <span className="text-fg">v{v.version}</span>
                        <span className="text-faint">{timeAgo(v.createdAt)}</span>
                        {!draft.builtin && <button className="text-accent-2 hover:underline" onClick={() => setDraft({ ...draft, content: v.content })}>{t('restore')}</button>}
                      </div>
                    ))}
                  </div>
                </Card>
              </div>
            </div>
          )}
        </section>
      </div>
      <PreviewModal open={preview} onClose={() => setPreview(false)} content={draft?.content} promptId={draft?.id} />
      <ConfirmDialog open={!!del} onClose={() => setDel(null)} danger title={t('Delete prompt?')} description={t('Delete "{name}" and all its versions?', { name: del?.name })} confirmLabel={t('Delete')} onConfirm={async () => { await api.deletePrompt(del.id); setSelId(null); load(); }} />
      <Modal open={importOpen} onClose={() => setImportOpen(false)} title={t('Import prompts')} description={t('Paste a DiffMind prompt export (JSON).')} footer={<><Button variant="ghost" onClick={() => setImportOpen(false)}>{t('Cancel')}</Button><Button variant="primary" onClick={async () => { const n = await attempt(() => api.importPrompts(importText), t('Import failed')); if (n !== undefined) { toast.success(`Imported ${n} prompt(s)`); setImportOpen(false); setImportText(''); load(); } }}>{t('Import')}</Button></>}>
        <Textarea rows={12} value={importText} onChange={(e) => setImportText(e.target.value)} className="font-mono text-[11px]" placeholder='{"format":"diffmind-prompts/1","prompts":[…]}' />
      </Modal>
    </div>
  );
}

