import { useEffect, useMemo, useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { Send, Columns2, Rows3, FileCode, FileX, ChevronLeft, AlertTriangle, CheckCheck, Filter, Info, ExternalLink, Gauge, Brain, GitCompare } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { api } from '@/services/api';
import { attempt, toast } from '@/stores/appStore';
import { Badge, Button, Checkbox, EmptyState, Segmented, Skeleton, Tabs, Tooltip } from '@/components/common/ui';
import { ConfirmDialog } from '@/components/common/Dialog';
import { PlatformBadge, StatusBadge } from '@/components/common/domain';
import { DiffViewer, lineAnchor } from '@/components/diff/DiffViewer';
import { FindingDetail, FindingListItem, SeverityBreakdown } from '@/components/review/Findings';
import { cn, shortSha, timeAgo, SEVERITIES, labelize, sevLabel } from '@/utils/format';
import { t } from '@/i18n';

export function ReviewWorkspace() {
  const { id } = useParams();
  const [data, setData] = useState(null);
  const [error, setError] = useState(null);
  const [selectedId, setSelectedId] = useState(null);
  const [mode, setMode] = useState('unified');
  const [rightTab, setRightTab] = useState('findings');
  const [fileFilter, setFileFilter] = useState(null);
  const [sevFilter, setSevFilter] = useState('all');
  const [checked, setChecked] = useState(new Set());
  const [includeSummary, setIncludeSummary] = useState(true);
  const [confirm, setConfirm] = useState(false);
  const [focusPath, setFocusPath] = useState(null);

  const load = () => api.getExecution(id).then(setData).catch(setError);
  useEffect(() => {
    load();
  }, [id]); // eslint-disable-line react-hooks/exhaustive-deps

  const findings = data?.findings || [];
  const selected = findings.find((f) => f.id === selectedId) || null;
  const visibleFindings = useMemo(() => findings.filter((f) => (sevFilter === 'all' || f.severity === sevFilter) && (!fileFilter || f.filePath === fileFilter)), [findings, sevFilter, fileFilter]);
  const publishable = findings.filter((f) => !['rejected', 'ignored', 'published'].includes(f.status));
  const approved = publishable.filter((f) => f.status === 'approved');
  const toPublish = checked.size ? publishable.filter((f) => checked.has(f.id)) : approved;
  const canPublish = data?.execution.requestNumber && data?.project?.platform !== 'local';
  const fileCounts = useMemo(() => {
    const m = {};
    findings.forEach((f) => (m[f.filePath] = (m[f.filePath] || 0) + 1));
    return m;
  }, [findings]);

  const select = (fid) => {
    setSelectedId(fid);
    const f = findings.find((x) => x.id === fid);
    if (f) {
      setFocusPath(f.filePath);
      if (f.mapping) {
        setTimeout(() => document.getElementById(lineAnchor(f.mapping.path, f.mapping.side, f.mapping.line))?.scrollIntoView({ behavior: 'smooth', block: 'center' }), 60);
      } else {
        setTimeout(() => document.getElementById(`file-${encodeURIComponent(f.filePath)}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' }), 60);
      }
    }
  };

  const update = async (fid, patch) => {
    const f = await attempt(() => api.updateFinding(fid, patch), t('Could not update finding'));
    if (f) setData((d) => ({ ...d, findings: d.findings.map((x) => (x.id === fid ? f : x)) }));
  };

  useEffect(() => {
    const onKey = (e) => {
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) return;
      const idx = visibleFindings.findIndex((f) => f.id === selectedId);
      if (e.key === 'j' || e.key === 'ArrowDown') { e.preventDefault(); const n = visibleFindings[Math.min(idx + 1, visibleFindings.length - 1)]; if (n) select(n.id); }
      if (e.key === 'k' || e.key === 'ArrowUp') { e.preventDefault(); const n = visibleFindings[Math.max(idx - 1, 0)]; if (n) select(n.id); }
      if (selected && e.key === 'a') update(selected.id, { status: 'approved' });
      if (selected && e.key === 'r') update(selected.id, { status: 'rejected' });
      if (selected && e.key === 'i') update(selected.id, { status: 'ignored' });
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  if (error) return <EmptyState icon={AlertTriangle} title={t('Review not found')} description={error.message} />;
  if (!data) return <div className="space-y-3 p-6"><Skeleton className="h-16" /><Skeleton className="h-[70vh]" /></div>;
  const e = data.execution;
  const p = data.project;
  const analyzedCount = e.files.filter((f) => f.analyzed).length;
  const notAnalyzed = e.files.filter((f) => !f.analyzed && !f.excluded);

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center gap-3 border-b border-line px-4 py-2.5">
        <Link to={p && e.requestNumber ? `/requests/${p.id}/${e.requestNumber}` : '/reviews'} className="rounded p-1 text-faint hover:bg-panel-2 hover:text-fg" aria-label={t('Back')}>
          <ChevronLeft className="size-4" />
        </Link>
        {p && <PlatformBadge platform={p.platform} />}
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-semibold text-fg">
            {e.requestNumber ? `#${e.requestNumber} ` : ''}
            {e.requestTitle}
          </div>
          <div className="truncate text-[11px] text-faint">
            {e.projectName} · {t('head')} <span className="font-mono">{shortSha(e.headSha)}</span> · {e.models.join(', ')} · {timeAgo(e.startedAt)}
          </div>
        </div>
        <StatusBadge status={e.status} />
        <Segmented value={mode} onChange={setMode} options={[{ value: 'unified', icon: Rows3, label: t('Unified') }, { value: 'split', icon: Columns2, label: t('Split') }]} />
        {canPublish && (
          <>
            <Checkbox checked={includeSummary} onChange={setIncludeSummary} label={<span className="text-xs text-dim">{t('Summary')}</span>} />
            <Tooltip content={checked.size ? t('{n} selected', { n: toPublish.length }) : t('{n} approved', { n: approved.length })}>
              <Button variant="primary" icon={Send} disabled={toPublish.length === 0 && !includeSummary} onClick={() => setConfirm(true)}>
                {t('Publish')} {toPublish.length ? `(${toPublish.length})` : ''}
              </Button>
            </Tooltip>
          </>
        )}
      </div>
      {e.status === 'failed' && (
        <div className="flex items-center gap-2 border-b border-danger/30 bg-danger/10 px-4 py-2 text-xs text-danger">
          <AlertTriangle className="size-3.5" /> {e.error}
        </div>
      )}
      {notAnalyzed.length > 0 && (
        <div className="flex items-center gap-2 border-b border-warn/30 bg-warn/10 px-4 py-2 text-xs text-warn">
          <AlertTriangle className="size-3.5" /> {t('Partial review: {n} file(s) were not analyzed —', { n: notAnalyzed.length })} {notAnalyzed.map((f) => f.path).slice(0, 4).join(', ')}
          {notAnalyzed.length > 4 ? '…' : ''}
        </div>
      )}
      <div className="flex min-h-0 flex-1">
        {/* Left: request info + files */}
        <aside className="flex w-[260px] shrink-0 flex-col border-r border-line bg-elev">
          <div className="border-b border-line px-3 py-3 text-[11px]">
            <div className="flex justify-between text-faint"><span>{t('Files analyzed')}</span><span className="text-fg">{analyzedCount} / {e.files.length}</span></div>
            <div className="mt-1.5 h-1.5 overflow-hidden rounded bg-panel-2"><div className="h-full rounded bg-accent" style={{ width: `${e.files.length ? (analyzedCount / e.files.length) * 100 : 0}%` }} /></div>
            <div className="mt-2 flex justify-between text-faint"><span>{t('Changes')}</span><span><span className="text-ok">+{e.files.reduce((n, f) => n + f.additions, 0)}</span> <span className="text-danger">−{e.files.reduce((n, f) => n + f.deletions, 0)}</span></span></div>
          </div>
          <div className="flex items-center justify-between px-3 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wider text-faint">
            {t('Changed files')} {fileFilter && <button onClick={() => setFileFilter(null)} className="normal-case tracking-normal text-accent-2">{t('clear')}</button>}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto pb-2">
            {e.files.map((f) => (
              <button
                key={f.path}
                onClick={() => { setFileFilter(fileFilter === f.path ? null : f.path); setFocusPath(f.path); document.getElementById(`file-${encodeURIComponent(f.path)}`)?.scrollIntoView({ behavior: 'smooth' }); }}
                className={cn('flex w-full items-center gap-2 px-3 py-1 text-left text-xs hover:bg-panel', fileFilter === f.path && 'bg-panel-2')}
                title={f.reason || f.path}
              >
                {f.analyzed ? <FileCode className="size-3.5 shrink-0 text-dim" /> : <FileX className="size-3.5 shrink-0 text-faint" />}
                <span className={cn('flex-1 truncate font-mono', f.analyzed ? 'text-fg' : 'text-faint')}>{f.path.split('/').pop()}</span>
                {fileCounts[f.path] > 0 && <span className="rounded bg-warn/15 px-1 text-[10px] text-warn">{fileCounts[f.path]}</span>}
              </button>
            ))}
          </div>
        </aside>

        {/* Center: diff */}
        <section className="min-w-0 flex-1 overflow-y-auto p-4">
          {data.diff ? (
            <DiffViewer diff={data.diff} findings={findings} mode={mode} selectedId={selectedId} onSelectFinding={select} coverage={e.files} focusPath={focusPath} />
          ) : (
            <EmptyState icon={Info} title={t('Diff not cached')} description={t('Source caching is disabled or the cache was cleared. Findings are still available on the right.')} />
          )}
        </section>

        {/* Right: summary + findings */}
        <aside className="flex w-[380px] shrink-0 flex-col border-l border-line bg-elev">
          <Tabs value={rightTab} onChange={setRightTab} className="px-2" tabs={[{ value: 'findings', label: t('Findings'), count: findings.length }, { value: 'summary', label: t('Summary') }]} />
          {rightTab === 'summary' && (
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4 text-[13px]">
              <div className="flex items-center justify-between">
                <span className="text-faint">{t('Overall risk')}</span>
                <Badge tone={{ critical: 'danger', high: 'danger', medium: 'warn', low: 'blue' }[e.overallRisk] || 'neutral'}>{e.overallRisk || '—'}</Badge>
              </div>
              <SeverityBreakdown findings={findings} />
              <CostPanel meta={e.meta} />
              <p className="whitespace-pre-wrap leading-relaxed text-dim">{e.summary || t('No summary.')}</p>
              {e.agentReports.length > 1 && (
                <div>
                  <div className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-faint">{t('Agents')}</div>
                  {e.agentReports.map((a, i) => (
                    <div key={`${a.providerId}-${i}`} className="mb-1 flex items-center justify-between rounded border border-line px-2 py-1 text-xs">
                      <span className="text-fg">{a.providerName} <span className="text-faint">· {a.model}</span></span>
                      <span className={a.ok ? 'text-dim' : 'text-danger'}>{a.ok ? `${t('{n} findings', { n: a.findingCount })} · ${(a.durationMs / 1000).toFixed(0)}s` : t('failed')}</span>
                    </div>
                  ))}
                </div>
              )}
              {e.testSuggestions.length > 0 && <List title={t('Test suggestions')} items={e.testSuggestions} />}
              {e.generalRecommendations.length > 0 && <List title={t('General recommendations')} items={e.generalRecommendations} />}
              {e.limitations.length > 0 && <List title={t('Limitations')} items={e.limitations} />}
              {data.published.length > 0 && (
                <div>
                  <div className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-faint">{t('Publish history')}</div>
                  {data.published.map((c) => (
                    <div key={c.id} className="flex items-center gap-2 text-xs">
                      <Badge tone={c.status === 'published' ? 'ok' : 'danger'}>{labelize(c.status)}</Badge>
                      <span className="text-dim">{labelize(c.kind)}{c.automatic ? ` · ${t('automatic')}` : ''}</span>
                      <span className="ml-auto text-faint">{timeAgo(c.createdAt)}</span>
                      {c.url && <button onClick={() => openUrl(c.url)} className="text-accent-2"><ExternalLink className="size-3" /></button>}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
          {rightTab === 'findings' && (
            <>
              <div className="flex items-center gap-1 border-b border-line px-3 py-2">
                <Filter className="size-3.5 text-faint" />
                {['all', ...SEVERITIES].map((s) => (
                  <button key={s} onClick={() => setSevFilter(s)} className={cn('rounded px-1.5 py-0.5 text-[11px]', sevFilter === s ? 'bg-panel-2 text-fg' : 'text-faint hover:text-dim')}>
                    {s === 'all' ? t('All') : sevLabel(s)}
                  </button>
                ))}
                {canPublish && (
                  <Tooltip content={t('Select all publishable')}>
                    <button className="ml-auto text-faint hover:text-fg" aria-label={t('Select all')} onClick={() => setChecked(checked.size ? new Set() : new Set(publishable.map((f) => f.id)))}>
                      <CheckCheck className="size-4" />
                    </button>
                  </Tooltip>
                )}
              </div>
              <div className="min-h-0 flex-1 overflow-y-auto">
                {visibleFindings.length === 0 && <EmptyState icon={CheckCheck} title={t('No findings')} description={findings.length ? t('No findings match the filter.') : t('The AI did not report any validated problems.')} />}
                {visibleFindings.map((f) => (
                  <FindingListItem
                    key={f.id}
                    f={f}
                    selected={f.id === selectedId}
                    selectable={canPublish && !['published', 'rejected', 'ignored'].includes(f.status)}
                    checked={checked.has(f.id)}
                    onCheck={(v) => { const n = new Set(checked); v ? n.add(f.id) : n.delete(f.id); setChecked(n); }}
                    onClick={() => { select(f.id); }}
                  />
                ))}
              </div>
              <div className="border-t border-line px-3 py-1.5 text-[10px] text-faint">{t('j/k navigate · a approve · r reject · i ignore')}</div>
            </>
          )}
          {rightTab === 'findings' && selected && (
            <div className="max-h-[45%] overflow-y-auto border-t border-line">
              <FindingDetail f={selected} onUpdate={update} />
            </div>
          )}
        </aside>
      </div>
      <ConfirmDialog
        open={confirm}
        onClose={() => setConfirm(false)}
        title={t('Publish to the pull/merge request?')}
        confirmLabel={t('Publish')}
        description={(includeSummary ? t('{n} finding(s) and a summary comment will be posted as COMMENT (never approve/request changes). The request head is re-checked first; stale reviews are refused.', { n: toPublish.length }) : t('{n} finding(s) will be posted as COMMENT (never approve/request changes). The request head is re-checked first; stale reviews are refused.', { n: toPublish.length }))}
        onConfirm={async () => {
          const r = await attempt(() => api.publishFindings(id, toPublish.map((f) => f.id), includeSummary), t('Publishing failed'));
          if (r) {
            if (r.failed) toast.error(t('Some comments failed'), t('{a} published, {b} failed', { a: r.published, b: r.failed }));
            else toast.success(t('Published'), t('{n} comment(s)', { n: r.published }) + (r.skippedDuplicates ? ', ' + t('{n} duplicates skipped', { n: r.skippedDuplicates }) : ''));
            setChecked(new Set());
            load();
          }
        }}
      >
        {toPublish.some((f) => !f.mapping) && <p className="text-xs text-warn">{t('{n} finding(s) cannot be mapped to a diff line and will be posted as general comments.', { n: toPublish.filter((f) => !f.mapping).length })}</p>}
      </ConfirmDialog>
    </div>
  );
}

function List({ title, items }) {
  return (
    <div>
      <div className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-faint">{title}</div>
      <ul className="list-disc space-y-1 pl-4 text-xs text-dim">
        {items.map((x, i) => <li key={i}>{x}</li>)}
      </ul>
    </div>
  );
}

const fmtTokens = (n) => (n >= 1000 ? `${(n / 1000).toFixed(n >= 10000 ? 0 : 1)}k` : String(n));

/** Effort, prompts and token usage of one review. */
function CostPanel({ meta }) {
  if (!meta || !meta.effort) return null;
  const used = meta.inputTokens ?? meta.estimatedInputTokens;
  return (
    <div className="space-y-1.5 rounded-lg border border-line bg-panel-2/60 p-2.5 text-xs">
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-faint"><Gauge className="size-3.5" />{t('Effort')}</span>
        <Tooltip content={meta.effortReason || ''}><Badge tone={{ low: 'ok', medium: 'blue', high: 'warn' }[meta.effort] || 'neutral'}>{labelize(meta.effort)}</Badge></Tooltip>
      </div>
      {meta.effortReason && <div className="text-[11px] text-faint">{meta.effortReason}</div>}
      <div className="flex items-center justify-between gap-2">
        <span className="text-faint">{meta.inputTokens != null ? t('Input tokens') : t('Input tokens (estimated)')}</span>
        <span className="font-mono text-dim">{fmtTokens(used)}{meta.outputTokens != null ? ` → ${fmtTokens(meta.outputTokens)}` : ''}</span>
      </div>
      {meta.promptNames?.length > 1 && (
        <div className="flex items-center justify-between gap-2">
          <span className="text-faint">{meta.promptMode === 'separate' ? t('Prompts (separate passes)') : t('Prompts (combined)')}</span>
          <span className="truncate text-right text-dim">{meta.promptNames.join(', ')}</span>
        </div>
      )}
      {meta.incrementalFrom && (
        <div className="flex items-center gap-1.5 text-dim"><GitCompare className="size-3.5 text-accent-2" />{t('Incremental: {n} unchanged file(s) skipped since {sha}', { n: meta.skippedUnchangedFiles, sha: meta.incrementalFrom.slice(0, 7) })}</div>
      )}
      {meta.usedProjectMemory && <div className="flex items-center gap-1.5 text-dim"><Brain className="size-3.5 text-accent-2" />{t('Project memory used')}</div>}
    </div>
  );
}
