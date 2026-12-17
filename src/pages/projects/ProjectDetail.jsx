import { useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { Save, Trash2, ExternalLink, RefreshCw, Zap, Settings2, Send, ShieldAlert, Layers, ListChecks, GitPullRequest, Plus, X, Brain, Gauge, ScrollText } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { api } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Button, Card, CardHeader, Field, Input, PageHeader, Select, Switch, Tabs, TagInput, Badge, Skeleton, Checkbox, EmptyState, Segmented, Textarea } from '@/components/common/ui';
import { ConfirmDialog } from '@/components/common/Dialog';
import { PlatformBadge, StatusBadge, kindLabel } from '@/components/common/domain';
import { CATEGORIES, SEVERITIES, labelize, timeAgo } from '@/utils/format';
import { t, LANGUAGES } from '@/i18n';

const INTERVALS = [2, 5, 10, 15, 30];
export const EFFORTS = ['auto', 'low', 'medium', 'high'];

function RulesAndPromptsCard({ r, upd, prompts }) {
  const extra = r.extraPromptIds || [];
  const available = prompts.filter((p) => p.enabled && p.id !== r.promptId);
  return (
    <Card>
      <CardHeader title={t('Project rules & prompts')} description={t('Team conventions applied to every review of this project, plus additional prompts to review against.')} />
      <div className="space-y-3 p-4">
        <Field label={t('Project rules')} hint={t('One rule per line. Sent compactly with every review; keep it short.')}>
          <Textarea rows={5} value={r.projectRules || ''} onChange={(e) => upd({ projectRules: e.target.value })} placeholder={t('e.g. Use async/await, never .Result · Public endpoints require [Authorize] · No raw SQL outside repositories')} />
        </Field>
        <Field label={t('Additional prompts')} hint={t('Reviewed together with the main prompt.')}>
          {available.length === 0 ? <div className="text-xs text-faint">{t('No other enabled prompts.')}</div> : (
            <div className="grid grid-cols-2 gap-x-4 gap-y-1.5">
              {available.map((p) => (
                <Checkbox key={p.id} label={p.name} checked={extra.includes(p.id)} onChange={(v) => upd({ extraPromptIds: v ? [...extra, p.id] : extra.filter((x) => x !== p.id) })} />
              ))}
            </div>
          )}
        </Field>
        {extra.length > 0 && (
          <Field label={t('How to apply multiple prompts')} hint={r.promptMode === 'separate' ? t('One AI pass per prompt: more focused, costs more tokens. Findings are merged.') : t('All prompts in a single AI pass: cheapest.')}>
            <Segmented value={r.promptMode || 'combined'} onChange={(v) => upd({ promptMode: v })} options={[{ value: 'combined', label: t('Combined') }, { value: 'separate', label: t('Separate passes') }]} />
          </Field>
        )}
      </div>
    </Card>
  );
}

function TokenCard({ r, upd }) {
  return (
    <Card>
      <CardHeader title={t('Token saving')} description={t('Spend only what a change needs.')} />
      <div className="space-y-3 p-4">
        <Field label={t('Effort')} hint={t('Auto picks low/medium/high from the size and risk of each change (auth, SQL, crypto, migrations… raise it; docs and lock files lower it).')}>
          <Segmented value={r.effort || 'auto'} onChange={(v) => upd({ effort: v })} options={EFFORTS.map((x) => ({ value: x, label: labelize(x) }))} />
        </Field>
        <Field label={t('Light model (low effort)')} hint={t('Optional cheaper model used for low-effort reviews, e.g. haiku or gpt-5-mini.')}>
          <Input value={r.lightModel || ''} onChange={(e) => upd({ lightModel: e.target.value || null })} placeholder={t('same model')} />
        </Field>
        <Switch label={t('Incremental re-review')} description={t('After new commits, review only files changed since the last review.')} checked={r.incremental ?? true} onChange={(v) => upd({ incremental: v })} />
        <Switch label={t('Project memory')} description={t('Remember the project structure instead of re-describing it on every review.')} checked={r.useProjectMemory ?? true} onChange={(v) => upd({ useProjectMemory: v })} />
        <Switch label={t('Remember rejected findings')} description={t('Rejected findings are not suggested again.')} checked={r.rememberRejections ?? true} onChange={(v) => upd({ rememberRejections: v })} />
      </div>
    </Card>
  );
}

function MemoryCard({ project }) {
  const [mem, setMem] = useState(null);
  const [notes, setNotes] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.getProjectMemory(project.id).then((m) => { setMem(m); setNotes(m.notes || ''); }).catch(() => setMem({}));
  }, [project.id]);
  const refresh = async () => {
    setBusy(true);
    const m = await attempt(() => api.refreshProjectMemory(project.id), t('Could not refresh project memory'));
    if (m) { setMem(m); toast.success(t('Project memory updated')); }
    setBusy(false);
  };
  const saveNotes = async () => {
    const m = await attempt(() => api.updateProjectMemoryNotes(project.id, notes), t('Could not save notes'));
    if (m) { setMem(m); toast.success(t('Notes saved')); }
  };
  return (
    <Card>
      <CardHeader
        title={<span className="inline-flex items-center gap-1.5"><Brain className="size-4 text-accent-2" />{t('Project memory')}</span>}
        description={mem?.generatedAt ? t('{n} files · built {time} · refreshed automatically every 7 days', { n: mem.fileCount, time: timeAgo(mem.generatedAt) }) : t('Built automatically on the first review, then reused.')}
        actions={<Button size="sm" icon={RefreshCw} loading={busy} onClick={refresh}>{t('Refresh')}</Button>}
      />
      <div className="space-y-3 p-4">
        {mem === null ? <Skeleton className="h-16" /> : mem.digest ? (
          <>
            {mem.frameworks?.length > 0 && <div className="flex flex-wrap gap-1">{mem.frameworks.map((f) => <Badge key={f} tone="blue">{f}</Badge>)}</div>}
            <pre className="max-h-48 overflow-auto rounded-lg border border-line bg-panel-2 p-2.5 font-mono text-[11px] leading-relaxed text-dim whitespace-pre-wrap">{mem.digest}</pre>
          </>
        ) : <div className="text-xs text-faint">{t('No memory yet.')}</div>}
        <Field label={t('Team notes')} hint={t('Architecture facts the AI should always know (sent with every review).')}>
          <Textarea rows={3} value={notes} onChange={(e) => setNotes(e.target.value)} placeholder={t('e.g. Clean architecture: Api → Application → Domain; EF Core in Infrastructure')} />
        </Field>
        <div className="flex justify-end"><Button size="sm" icon={Save} disabled={notes === (mem?.notes || '')} onClick={saveNotes}>{t('Save notes')}</Button></div>
      </div>
    </Card>
  );
}

function ReviewTab({ s, set, providers, profiles, prompts }) {
  const r = s.review;
  const upd = (patch) => set({ ...s, review: { ...r, ...patch } });
  const provider = providers.find((p) => p.id === r.providerId);
  return (
    <div className="grid grid-cols-2 gap-4">
      <div className="space-y-4">
      <Card>
        <CardHeader title={t('AI & prompt')} description={t('Overrides for this project only. Empty fields fall back to the review profile, then global defaults.')} />
        <div className="space-y-3 p-4">
          <Switch label={t('Reviews enabled')} checked={r.enabled} onChange={(v) => upd({ enabled: v })} />
          <Field label={t('Default review profile')}>
            <Select value={r.profileId} onChange={(v) => upd({ profileId: v })} placeholder={t('— none —')} options={profiles.map((p) => ({ value: p.id, label: p.name }))} />
          </Field>
          <Field label={t('AI provider')} hint={provider ? `${kindLabel(provider.kind)} · ${provider.locality === 'local' ? t('local inference') : t('remote inference')}` : t('Uses the profile or global default provider')}>
            <Select value={r.providerId} onChange={(v) => upd({ providerId: v })} placeholder={t('— from profile / default —')} options={providers.map((p) => ({ value: p.id, label: `${p.name} (${kindLabel(p.kind)})` }))} />
          </Field>
          <Field label={t('Model')} hint={t('Leave empty to use the provider\'s default model')}>
            <Input value={r.model || ''} onChange={(e) => upd({ model: e.target.value || null })} placeholder={provider?.model || t('provider default')} />
          </Field>
          <Field label={t('Review & comment language')} hint={t('Language of AI findings, summaries and comments published for this project.')}>
            <Select value={r.language} onChange={(v) => upd({ language: v })} placeholder={t('Application default')} options={LANGUAGES} />
          </Field>
          <Field label={t('Prompt')}>
            <Select value={r.promptId} onChange={(v) => upd({ promptId: v })} placeholder={t('— from profile / default prompt —')} options={prompts.filter((p) => p.enabled).map((p) => ({ value: p.id, label: p.name }))} />
          </Field>
          <div className="grid grid-cols-3 gap-2">
            <Field label={t('Intensity')}>
              <Select value={r.intensity} onChange={(v) => upd({ intensity: v })} placeholder={t('profile')} options={['light', 'standard', 'deep'].map((x) => ({ value: x, label: labelize(x) }))} />
            </Field>
            <Field label={t('Min severity')}>
              <Select value={r.minSeverity} onChange={(v) => upd({ minSeverity: v })} placeholder={t('profile')} options={SEVERITIES.map((x) => ({ value: x, label: labelize(x) }))} />
            </Field>
            <Field label={t('Min confidence')}>
              <Input type="number" min={0} max={1} step={0.05} value={r.minConfidence ?? ''} onChange={(e) => upd({ minConfidence: e.target.value === '' ? null : Number(e.target.value) })} placeholder={t('profile')} />
            </Field>
          </div>
        </div>
      </Card>
      <RulesAndPromptsCard r={r} upd={upd} prompts={prompts} />
      <TokenCard r={r} upd={upd} />
      </div>
      <div className="space-y-4">
        <Card>
          <CardHeader title={t('Scope')} />
          <div className="space-y-3 p-4">
            <Field label={t('Review categories')} hint={t('Empty = all categories from the profile')}>
              <div className="flex flex-wrap gap-x-4 gap-y-1.5">
                {CATEGORIES.map((c) => (
                  <Checkbox key={c} label={labelize(c)} checked={r.categories.includes(c)} onChange={(v) => upd({ categories: v ? [...r.categories, c] : r.categories.filter((x) => x !== c) })} />
                ))}
              </div>
            </Field>
            <Field label={t('Included file patterns')} hint={t('Glob patterns. Empty = all files.')}>
              <TagInput value={r.includedPatterns} onChange={(v) => upd({ includedPatterns: v })} placeholder={t('src/**, *.cs')} />
            </Field>
            <Field label={t('Excluded file patterns')} hint={t('Added to built-in exclusions (node_modules, bin, obj, dist, lock files, generated files…)')}>
              <TagInput value={r.excludedPatterns} onChange={(v) => upd({ excludedPatterns: v })} placeholder={t('*.Designer.cs, legacy/')} />
            </Field>
            <Field label={t('Max concurrent reviews (this project)')}>
              <Input type="number" min={1} max={8} value={r.maxConcurrentReviews} onChange={(e) => upd({ maxConcurrentReviews: Math.max(1, Number(e.target.value) || 1) })} />
            </Field>
          </div>
        </Card>
        <Card>
          <CardHeader title={t('Multi-agent review')} description={t('Run additional providers on the same request and merge their findings.')} />
          <div className="space-y-3 p-4">
            <Switch label={t('Enable multi-agent')} checked={r.multiAgentEnabled} onChange={(v) => upd({ multiAgentEnabled: v })} />
            {r.multiAgentEnabled && (
              <div className="space-y-1.5">
                {providers.filter((p) => p.id !== r.providerId).map((p) => (
                  <Checkbox key={p.id} label={`${p.name} (${kindLabel(p.kind)})`} checked={r.additionalProviderIds.includes(p.id)} onChange={(v) => upd({ additionalProviderIds: v ? [...r.additionalProviderIds, p.id] : r.additionalProviderIds.filter((x) => x !== p.id) })} />
                ))}
              </div>
            )}
          </div>
        </Card>
        <Card>
          <CardHeader title={t('Profile rules')} description={t('Use a different profile for specific target branches, labels or files.')} />
          <div className="space-y-2 p-4">
            {r.profileRules.map((rule, i) => (
              <div key={i} className="flex gap-2">
                <Select className="w-36" value={rule.kind} onChange={(v) => upd({ profileRules: r.profileRules.map((x, j) => (j === i ? { ...x, kind: v } : x)) })} options={[{ value: 'target_branch', label: t('Target branch') }, { value: 'label', label: t('Label') }, { value: 'file_pattern', label: t('File pattern') }]} />
                <Input value={rule.value} onChange={(e) => upd({ profileRules: r.profileRules.map((x, j) => (j === i ? { ...x, value: e.target.value } : x)) })} placeholder={t('main / security / **/*.sql')} />
                <Select value={rule.profileId} onChange={(v) => upd({ profileRules: r.profileRules.map((x, j) => (j === i ? { ...x, profileId: v } : x)) })} options={profiles.map((p) => ({ value: p.id, label: p.name }))} placeholder={t('profile…')} />
                <Button variant="ghost" size="md" icon={X} aria-label={t('Remove rule')} onClick={() => upd({ profileRules: r.profileRules.filter((_, j) => j !== i) })} />
              </div>
            ))}
            <Button size="sm" icon={Plus} disabled={!profiles.length} onClick={() => upd({ profileRules: [...r.profileRules, { kind: 'target_branch', value: '', profileId: profiles[0]?.id }] })}>
              {t('Add rule')}
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
}

function AutomationTab({ s, set, isLocal }) {
  const a = s.automation;
  const tr = a.triggers;
  const upd = (patch) => set({ ...s, automation: { ...a, ...patch } });
  const updT = (patch) => upd({ triggers: { ...tr, ...patch } });
  if (isLocal) return <Card><EmptyState icon={Zap} title={t('Not available for local repositories')} description={t('Automation polls GitHub/GitLab for new pull and merge requests. Local repositories are reviewed manually.')} /></Card>;
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Automatic analysis')} description={t('Polls this repository locally and queues AI reviews for matching events.')} />
        <div className="space-y-3 p-4">
          <Switch label={t('Enable automation for this project')} description={t('Off by default. Analysis and publishing are separate settings.')} checked={a.enabled} onChange={(v) => upd({ enabled: v })} />
          <Switch label={t('Paused')} checked={a.paused} onChange={(v) => upd({ paused: v })} />
          <Field label={t('Polling interval')}>
            <div className="flex flex-wrap gap-1.5">
              {INTERVALS.map((m) => (
                <Button key={m} size="sm" variant={a.pollIntervalMinutes === m ? 'primary' : 'secondary'} onClick={() => upd({ pollIntervalMinutes: m })}>
                  {m} min
                </Button>
              ))}
              <Input type="number" min={1} max={1440} className="w-24" value={a.pollIntervalMinutes} onChange={(e) => upd({ pollIntervalMinutes: Math.max(1, Number(e.target.value) || 1) })} />
            </div>
          </Field>
          <div className="border-t border-line pt-3">
            <div className="mb-1 text-xs font-medium text-dim">{t('Triggers')}</div>
            <Switch label={t('New pull/merge request opened')} checked={tr.onOpened} onChange={(v) => updT({ onOpened: v })} />
            <Switch label={t('New commits pushed')} checked={tr.onNewCommits} onChange={(v) => updT({ onNewCommits: v })} />
            <Switch label={t('Reopened')} checked={tr.onReopened} onChange={(v) => updT({ onReopened: v })} />
            <Switch label={t('Draft → ready for review')} checked={tr.onReadyForReview} onChange={(v) => updT({ onReadyForReview: v })} />
            <Switch label={t('Target branch changed')} checked={tr.onTargetBranchChanged} onChange={(v) => updT({ onTargetBranchChanged: v })} />
            <Switch label={t('Selected label added')} checked={tr.onLabelAdded} onChange={(v) => updT({ onLabelAdded: v })} />
            {tr.onLabelAdded && <TagInput value={tr.triggerLabels} onChange={(v) => updT({ triggerLabels: v })} placeholder={t('ai-review')} />}
            <Switch label={t('Review requests already open at first sync')} description={t('Otherwise the first synchronization only records a baseline.')} checked={tr.reviewExistingOnFirstSync} onChange={(v) => updT({ reviewExistingOnFirstSync: v })} />
            <Switch label={t('Automatic re-review on new commits')} checked={a.autoRereview} onChange={(v) => upd({ autoRereview: v })} />
          </div>
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Rules')} description={t('Evaluated before any AI request is made.')} />
        <div className="space-y-3 p-4">
          <Switch label={t('Ignore draft requests')} checked={a.ignoreDrafts} onChange={(v) => upd({ ignoreDrafts: v })} />
          <Switch label={t('Ignore bot authors')} checked={a.ignoreBots} onChange={(v) => upd({ ignoreBots: v })} />
          <Field label={t('Ignored authors')}><TagInput value={a.ignoredAuthors} onChange={(v) => upd({ ignoredAuthors: v })} placeholder={t('username')} /></Field>
          <Field label={t('Ignored labels')}><TagInput value={a.ignoredLabels} onChange={(v) => upd({ ignoredLabels: v })} placeholder={t('wip, skip-ai')} /></Field>
          <Field label={t('Required labels')}><TagInput value={a.requiredLabels} onChange={(v) => upd({ requiredLabels: v })} placeholder={t('needs-review')} /></Field>
          <Field label={t('Allowed target branches')} hint={t('Empty = all. Supports prefix wildcards like release/*')}><TagInput value={a.allowedTargetBranches} onChange={(v) => upd({ allowedTargetBranches: v })} placeholder={t('main, development')} /></Field>
          <Field label={t('Excluded target branches')}><TagInput value={a.excludedTargetBranches} onChange={(v) => upd({ excludedTargetBranches: v })} /></Field>
          <Field label={t('Excluded source branches')}><TagInput value={a.excludedSourceBranches} onChange={(v) => upd({ excludedSourceBranches: v })} placeholder="dependabot/*" /></Field>
          <div className="grid grid-cols-2 gap-2">
            <Field label={t('Min changed lines')}><Input type="number" min={0} value={a.minChangedLines ?? ''} onChange={(e) => upd({ minChangedLines: e.target.value === '' ? null : Number(e.target.value) })} /></Field>
            <Field label={t('Max changed lines')}><Input type="number" min={0} value={a.maxChangedLines ?? ''} onChange={(e) => upd({ maxChangedLines: e.target.value === '' ? null : Number(e.target.value) })} /></Field>
          </div>
        </div>
      </Card>
    </div>
  );
}

const ACTIONS = () => [
  { value: 'publish', label: t('Publish') },
  { value: 'require_approval', label: t('Require approval') },
  { value: 'do_not_publish', label: t('Do not publish') },
];

function PublishingTab({ s, set, isLocal }) {
  const p = s.publishing;
  const upd = (patch) => set({ ...s, publishing: { ...p, ...patch } });
  if (isLocal) return <Card><EmptyState icon={Send} title={t('Local reviews are never published')} description={t('Findings for local repositories stay on this computer.')} /></Card>;
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Publishing policy')} description={t('Automatic analysis and automatic publishing are separate. DiffMind never approves, requests changes or merges.')} />
        <div className="space-y-2 p-4">
          {[
            ['manual', t('Manual'), t('AI reviews and saves results. You approve each comment before it is published.')],
            ['selective', t('Selective auto-publish'), t('Publish findings that match per-severity rules; others wait for approval.')],
            ['full_auto', t('Full auto-publish'), t('Publish all findings that pass confidence, severity, mapping, duplicate and stale-SHA checks.')],
          ].map(([v, title, desc]) => (
            <label key={v} className={`flex cursor-pointer gap-3 rounded-md border p-3 ${p.mode === v ? 'border-accent-2 bg-accent-2/5' : 'border-line hover:border-line-strong'}`}>
              <input type="radio" name="mode" checked={p.mode === v} onChange={() => upd({ mode: v, autoPublishAcknowledged: v === 'manual' ? false : p.autoPublishAcknowledged })} className="mt-1 accent-[var(--accent-2)]" />
              <span>
                <span className="block text-[13px] font-medium text-fg">{title}</span>
                <span className="mt-0.5 block text-xs text-faint">{desc}</span>
              </span>
            </label>
          ))}
          {p.mode !== 'manual' && (
            <div className="rounded-md border border-warn/30 bg-warn/10 p-3 text-xs text-warn">
              <div className="flex gap-2">
                <ShieldAlert className="size-4 shrink-0" />
                <div>
                  {t('Comments will be posted to the original pull/merge request without asking you each time. Only inline findings with a validated diff position and verified evidence are auto-published; the request head is re-checked before posting.')}
                  <div className="mt-2 text-fg">
                    <Checkbox checked={p.autoPublishAcknowledged} onChange={(v) => upd({ autoPublishAcknowledged: v })} label={t('I understand and want to enable automatic publishing for this project')} />
                  </div>
                </div>
              </div>
            </div>
          )}
          <Switch label={t('Publish a review summary comment')} checked={p.publishSummary} onChange={(v) => upd({ publishSummary: v })} />
          <Switch label={t('Comment "reviewed, no issues found" on clean reviews')} description={t('Automatic modes only: when there is nothing to post and nothing waiting for approval, the PR still gets a short reviewed comment.')} checked={p.postCleanResult ?? true} onChange={(v) => upd({ postCleanResult: v })} />
        </div>
      </Card>
      <Card>
        <CardHeader title={t('Thresholds')} />
        <div className="space-y-3 p-4">
          <Field label={t('Minimum confidence: {n}%', { n: Math.round(p.minConfidence * 100) })}>
            <input type="range" min={0} max={1} step={0.05} value={p.minConfidence} onChange={(e) => upd({ minConfidence: Number(e.target.value) })} className="w-full accent-[var(--accent)]" />
          </Field>
          {p.mode === 'selective' &&
            SEVERITIES.map((sev) => (
              <div key={sev} className="flex items-center justify-between gap-3">
                <span className="text-[13px] text-dim">{labelize(sev)}</span>
                <Select className="w-48" value={p[sev]} onChange={(v) => upd({ [sev]: v })} options={ACTIONS()} />
              </div>
            ))}
          {p.mode === 'full_auto' && (
            <>
              <Field label={t('Allowed severities')}>
                <div className="flex flex-wrap gap-x-4 gap-y-1">
                  {SEVERITIES.map((sev) => (
                    <Checkbox key={sev} label={labelize(sev)} checked={p.allowedSeverities.includes(sev)} onChange={(v) => upd({ allowedSeverities: v ? [...p.allowedSeverities, sev] : p.allowedSeverities.filter((x) => x !== sev) })} />
                  ))}
                </div>
              </Field>
            </>
          )}
          <Field label={t('Maximum comments per automatic publish')}>
            <Input type="number" min={1} max={100} value={p.maxComments} onChange={(e) => upd({ maxComments: Math.max(1, Number(e.target.value) || 1) })} />
          </Field>
        </div>
      </Card>
    </div>
  );
}

function OverviewTab({ project }) {
  const [execs, setExecs] = useState(null);
  const [jobs, setJobs] = useState([]);
  const [requests, setRequests] = useState([]);
  useEffect(() => {
    api.listExecutions({ projectId: project.id, limit: 10 }).then(setExecs).catch(() => setExecs([]));
    api.listJobs({ projectId: project.id, limit: 10 }).then(setJobs).catch(() => {});
    api.listRequests(project.id, 'open').then(setRequests).catch(() => {});
  }, [project.id]);
  return (
    <div className="grid grid-cols-2 gap-4">
      <Card>
        <CardHeader title={t('Open requests (last sync)')} actions={project.platform !== 'local' && <Link to={`/requests?platform=${project.platform}&project=${project.id}`} className="text-xs text-accent-2 hover:underline">{t('Open list')}</Link>} />
        {requests.length === 0 ? <div className="px-4 py-6 text-xs text-faint">{project.platform === 'local' ? t('Local repository — use Local repositories to review changes.') : t('No synchronized requests yet. Refresh from the requests page.')}</div> : (
          <div className="divide-y divide-line">
            {requests.slice(0, 8).map((r) => (
              <Link key={r.id} to={`/requests/${project.id}/${r.request.number}`} className="flex items-center gap-2 px-4 py-2 text-[13px] hover:bg-panel-2">
                <GitPullRequest className="size-3.5 text-faint" />
                <span className="text-faint">#{r.request.number}</span>
                <span className="flex-1 truncate text-fg">{r.request.title}</span>
                {r.lastReviewStatus && <StatusBadge status={r.lastReviewStatus} />}
              </Link>
            ))}
          </div>
        )}
      </Card>
      <div className="space-y-4">
        <MemoryCard project={project} />
        <Card>
          <CardHeader title={t('Recent reviews')} />
          {execs === null ? <Skeleton className="m-4 h-16" /> : execs.length === 0 ? <div className="px-4 py-6 text-xs text-faint">{t('No reviews yet.')}</div> : (
            <div className="divide-y divide-line">
              {execs.map((e) => (
                <Link key={e.id} to={`/reviews/${e.id}`} className="flex items-center gap-2 px-4 py-2 text-[13px] hover:bg-panel-2">
                  <span className="flex-1 truncate text-fg">{e.requestNumber ? `#${e.requestNumber} ` : ''}{e.requestTitle}</span>
                  <span className="text-[11px] text-faint">{e.findingCount} · {timeAgo(e.startedAt)}</span>
                  <StatusBadge status={e.status} />
                </Link>
              ))}
            </div>
          )}
        </Card>
        <Card>
          <CardHeader title={t('Recent automation jobs')} />
          {jobs.length === 0 ? <div className="px-4 py-6 text-xs text-faint">{t('No jobs.')}</div> : (
            <div className="divide-y divide-line">
              {jobs.map((j) => (
                <div key={j.id} className="flex items-center gap-2 px-4 py-2 text-[13px]">
                  <span className="text-faint">#{j.requestNumber}</span>
                  <span className="flex-1 truncate text-dim">{labelize(j.trigger)} · {timeAgo(j.createdAt)}</span>
                  <StatusBadge status={j.status} />
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}

export function ProjectDetail() {
  const { id } = useParams();
  const navigate = useNavigate();
  const { projects, providers, refreshProjects } = useApp();
  const project = projects.find((p) => p.id === id);
  const [tab, setTab] = useState('overview');
  const [saved, setSaved] = useState(null);
  const [draft, setDraft] = useState(null);
  const [profiles, setProfiles] = useState([]);
  const [prompts, setPrompts] = useState([]);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    api.getProjectSettings(id).then((s) => { setSaved(s); setDraft(s); }).catch((e) => toast.error(t('Could not load settings'), e));
    api.listProfiles().then(setProfiles).catch(() => {});
    api.listPrompts().then(setPrompts).catch(() => {});
  }, [id]);

  const dirty = useMemo(() => JSON.stringify(saved) !== JSON.stringify(draft), [saved, draft]);
  if (!project) return <EmptyState title={t('Project not found')} />;
  const isLocal = project.platform === 'local';

  const save = async () => {
    setSaving(true);
    const s = await attempt(() => api.updateProjectSettings(id, draft), t('Could not save settings'));
    setSaving(false);
    if (s) {
      setSaved(s);
      setDraft(s);
      toast.success(t('Project settings saved'), t('Only this project was changed.'));
    }
  };

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <PlatformBadge platform={project.platform} />
            {project.namespace ? <span className="text-faint">{project.namespace} /</span> : null} {project.name}
          </span>
        }
        description={`${project.description || t('No description')} · ${t('default branch')} ${project.defaultBranch || '—'}`}
        actions={
          <>
            {project.webUrl && <Button icon={ExternalLink} onClick={() => openUrl(project.webUrl)}>{t('Open')}</Button>}
            {!isLocal && <Button icon={RefreshCw} onClick={async () => { const r = await attempt(() => api.pollNow(id), t('Sync failed')); if (r) toast.success(t('Synchronized'), t('{a} open requests · {b} jobs queued', { a: r.requestsSeen, b: r.jobsCreated })); }}>{t('Sync now')}</Button>}
            <Button variant="primary" icon={Save} disabled={!dirty} loading={saving} onClick={save}>{t('Save changes')}</Button>
          </>
        }
      />
      <div className="px-6 pt-2">
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'overview', label: t('Overview'), icon: Layers },
            { value: 'review', label: t('Review configuration'), icon: Settings2 },
            { value: 'automation', label: t('Automation'), icon: Zap },
            { value: 'publishing', label: t('Publishing'), icon: Send },
            { value: 'danger', label: t('Manage'), icon: ListChecks },
          ]}
        />
      </div>
      <div className="p-6">
        {!draft ? (
          <Skeleton className="h-64 rounded-lg" />
        ) : tab === 'overview' ? (
          <OverviewTab project={project} />
        ) : tab === 'review' ? (
          <ReviewTab s={draft} set={setDraft} providers={providers} profiles={profiles} prompts={prompts} />
        ) : tab === 'automation' ? (
          <AutomationTab s={draft} set={setDraft} isLocal={isLocal} />
        ) : tab === 'publishing' ? (
          <PublishingTab s={draft} set={setDraft} isLocal={isLocal} />
        ) : (
          <Card>
            <CardHeader title={t('Manage project')} />
            <div className="space-y-3 p-4 text-[13px]">
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-fg">{t('Clear review history')}</div>
                  <div className="text-xs text-faint">{t('Deletes local reviews, findings and finished jobs for this project.')}</div>
                </div>
                <Button onClick={async () => { await attempt(() => api.clearHistory(id)); toast.success(t('History cleared')); }}>{t('Clear history')}</Button>
              </div>
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-fg">{t('Remove project')}</div>
                  <div className="text-xs text-faint">{t('Removes configuration and history from DiffMind. The repository itself is not touched.')}</div>
                </div>
                <Button variant="danger" icon={Trash2} onClick={() => setConfirmDelete(true)}>{t('Remove')}</Button>
              </div>
              {dirty && <Badge tone="warn">{t('Unsaved changes')}</Badge>}
            </div>
          </Card>
        )}
      </div>
      <ConfirmDialog
        open={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        danger
        title={t('Remove project?')}
        description={`Remove ${project.name} and all its local reviews and settings from DiffMind? This cannot be undone.`}
        confirmLabel={t('Remove project')}
        onConfirm={async () => {
          await api.deleteProject(id);
          await refreshProjects();
          navigate('/projects');
        }}
      />
    </div>
  );
}
