import { useEffect, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { Zap, Pause, Play, RotateCcw, RefreshCw, X, ScrollText, ArrowUp, ArrowDown, ExternalLink, Eye, Clock, Activity, CircleCheck, CircleX, Hourglass, Settings2, Server, Bot } from 'lucide-react';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, CardHeader, EmptyState, IconButton, PageHeader, Select, Skeleton, Stat, Tabs } from '@/components/common/ui';
import { Modal } from '@/components/common/Dialog';
import { PlatformBadge, StatusBadge, LocalityBadge } from '@/components/common/domain';
import { labelize, enumLabel, shortSha, timeAgo, cn } from '@/utils/format';
import { t } from '@/i18n';

const STATUSES = ['pending', 'fetching', 'preparing', 'analyzing', 'validating', 'awaiting_approval', 'publishing', 'completed', 'partially_completed', 'skipped', 'failed', 'cancelled'];

function JobLogs({ job, onClose }) {
  const [j, setJ] = useState(job);
  useEffect(() => {
    if (!job) return undefined;
    setJ(job);
    const timer = setInterval(() => api.getJob(job.id).then(setJ).catch(() => {}), 2000);
    return () => clearInterval(timer);
  }, [job]);
  return (
    <Modal open={!!job} onClose={onClose} size="lg" title={j ? `${t('Job')} · #${j.requestNumber} · ${labelize(j.trigger)}` : ''} description={j && `${j.projectName} · ${t('head')} ${shortSha(j.headSha)} · ${t('fingerprint')} ${j.fingerprint.slice(0, 12)}…`}>
      {j && (
        <div className="space-y-3">
          <div className="flex flex-wrap gap-2 text-xs">
            <StatusBadge status={j.status} />
            <Badge>{t('created')} {timeAgo(j.createdAt)}</Badge>
            {j.startedAt && <Badge>{t('started')} {timeAgo(j.startedAt)}</Badge>}
            {j.completedAt && <Badge>{t('finished')} {timeAgo(j.completedAt)}</Badge>}
            {j.model && <Badge tone="blue">{j.model}</Badge>}
            {j.promptVersion && <Badge>{t('prompt')} {j.promptVersion}</Badge>}
          </div>
          {j.failureReason && <div className="rounded-md border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">{j.failureReason}</div>}
          <div className="max-h-[50vh] overflow-y-auto rounded-md border border-line bg-elev p-3 font-mono text-[11px] leading-relaxed">
            {j.logs.length === 0 && <span className="text-faint">{t('No log entries yet.')}</span>}
            {j.logs.map((l, i) => (
              <div key={i} className={cn(l.level === 'error' ? 'text-danger' : 'text-dim')}>
                <span className="text-faint">{new Date(l.ts).toLocaleTimeString()}</span> {l.message}
              </div>
            ))}
          </div>
          {j.executionId && (
            <Link to={`/reviews/${j.executionId}`} onClick={onClose}>
              <Button icon={Eye}>{t('Open review results')}</Button>
            </Link>
          )}
        </div>
      )}
    </Modal>
  );
}

function JobQueue({ projects, providers }) {
  const [filter, setFilter] = useState({ status: null, projectId: null, platform: null, providerId: null });
  const [jobs, setJobs] = useState(null);
  const [logJob, setLogJob] = useState(null);
  const load = () => api.listJobs({ ...filter, limit: 300 }).then(setJobs).catch(() => setJobs([]));
  useEffect(() => {
    load();
    const off = onEvent(EVENTS.jobUpdated, load);
    const timer = setInterval(load, 10000);
    return () => { off(); clearInterval(timer); };
  }, [filter]); // eslint-disable-line react-hooks/exhaustive-deps
  const act = async (fn, msg) => { if ((await attempt(fn)) !== undefined) { if (msg) toast.success(msg); load(); } };
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap gap-2">
        <Select className="w-44" value={filter.status} onChange={(v) => setFilter({ ...filter, status: v })} placeholder={t('Any status')} options={STATUSES.map((s) => ({ value: s, label: labelize(s) }))} />
        <Select className="w-56" value={filter.projectId} onChange={(v) => setFilter({ ...filter, projectId: v })} placeholder={t('All projects')} options={projects.filter((p) => p.platform !== 'local').map((p) => ({ value: p.id, label: `${p.namespace}/${p.name}` }))} />
        <Select className="w-36" value={filter.platform} onChange={(v) => setFilter({ ...filter, platform: v })} placeholder={t('All platforms')} options={[{ value: 'github', label: t('GitHub') }, { value: 'gitlab', label: t('GitLab') }]} />
        <Select className="w-48" value={filter.providerId} onChange={(v) => setFilter({ ...filter, providerId: v })} placeholder={t('All AI providers')} options={providers.map((p) => ({ value: p.id, label: p.name }))} />
        <Button className="ml-auto" icon={RotateCcw} onClick={() => act(() => api.retryFailedJobs(filter.projectId), t('Failed jobs re-queued'))}>{t('Retry failed')}</Button>
      </div>
      <Card className="overflow-hidden">
        {jobs === null ? (
          <div className="space-y-2 p-4">{[0, 1, 2].map((i) => <Skeleton key={i} className="h-10" />)}</div>
        ) : jobs.length === 0 ? (
          <EmptyState icon={Zap} title={t('Queue is empty')} description={t('Jobs appear here when automation detects new or updated requests.')} />
        ) : (
          <table className="w-full text-[13px]">
            <thead className="border-b border-line text-left text-[11px] uppercase tracking-wider text-faint">
              <tr>
                <th className="px-4 py-2 font-medium">{t('Request')}</th>
                <th className="px-2 py-2 font-medium">{t('Trigger')}</th>
                <th className="px-2 py-2 font-medium">{t('Model')}</th>
                <th className="px-2 py-2 font-medium">{t('Priority')}</th>
                <th className="px-2 py-2 font-medium">{t('Created')}</th>
                <th className="px-2 py-2 font-medium">{t('Status')}</th>
                <th className="px-4 py-2 text-right font-medium">{t('Actions')}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {jobs.map((j) => (
                <tr key={j.id} className="hover:bg-panel-2/60">
                  <td className="max-w-[340px] px-4 py-2">
                    <div className="flex items-center gap-2">
                      <PlatformBadge platform={j.platform} />
                      <span className="truncate text-fg">#{j.requestNumber} {j.requestTitle}</span>
                    </div>
                    <div className="mt-0.5 truncate text-[11px] text-faint">{j.projectName} · {shortSha(j.headSha)}{j.failureReason ? ` · ${j.failureReason}` : ''}</div>
                  </td>
                  <td className="px-2 py-2 text-dim">{labelize(j.trigger)}</td>
                  <td className="max-w-[140px] truncate px-2 py-2 text-dim">{j.model || t('default')}</td>
                  <td className="px-2 py-2">
                    <span className="flex items-center gap-0.5">
                      <span className="w-6 tabular-nums text-dim">{j.priority}</span>
                      {j.status === 'pending' && (
                        <>
                          <IconButton size="sm" icon={ArrowUp} label={t('Raise priority')} onClick={() => act(() => api.setJobPriority(j.id, j.priority + 1))} />
                          <IconButton size="sm" icon={ArrowDown} label={t('Lower priority')} onClick={() => act(() => api.setJobPriority(j.id, j.priority - 1))} />
                        </>
                      )}
                    </span>
                  </td>
                  <td className="px-2 py-2 text-faint">{timeAgo(j.createdAt)}</td>
                  <td className="px-2 py-2"><StatusBadge status={j.status} /></td>
                  <td className="px-4 py-2">
                    <div className="flex justify-end gap-0.5">
                      <IconButton size="sm" icon={ScrollText} label={t('Execution logs')} onClick={() => setLogJob(j)} />
                      <Link to={`/requests/${j.projectId}/${j.requestNumber}`}><IconButton size="sm" icon={ExternalLink} label={t('Open request')} /></Link>
                      {j.executionId && <Link to={`/reviews/${j.executionId}`}><IconButton size="sm" icon={Eye} label={t('Open results')} /></Link>}
                      {['failed', 'cancelled', 'skipped'].includes(j.status) && <IconButton size="sm" icon={RotateCcw} label={t('Retry')} onClick={() => act(() => api.retryJob(j.id), t('Job re-queued'))} />}
                      {!['completed', 'partially_completed', 'failed', 'cancelled', 'skipped'].includes(j.status) && <IconButton size="sm" icon={X} label={t('Cancel')} onClick={() => act(() => api.cancelJob(j.id), t('Job cancelled'))} />}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
      <JobLogs job={logJob} onClose={() => setLogJob(null)} />
    </div>
  );
}

export function AutomationCenter() {
  const { projects, providers, saveSettings } = useApp();
  const [params, setParams] = useSearchParams();
  const tab = params.get('tab') || 'overview';
  const [ov, setOv] = useState(null);
  const [loadError, setLoadError] = useState(null);
  const load = () => api.automationOverview().then((v) => { setOv(v); setLoadError(null); }).catch((e) => setLoadError(e?.message || String(e)));
  useEffect(() => {
    load();
    const offs = [onEvent(EVENTS.jobUpdated, load), onEvent(EVENTS.syncCompleted, load), onEvent(EVENTS.automationStatus, load)];
    const timer = setInterval(load, 15000);
    return () => { offs.forEach((o) => o()); clearInterval(timer); };
  }, []);

  const toggleGlobal = async () => {
    await attempt(async () => { await api.setAutomationPaused(!ov.paused); await saveSettings({ automationPaused: !ov.paused }); });
    load();
  };

  return (
    <div>
      <PageHeader
        icon={Zap}
        title={t('Automation center')}
        description={t('Local polling, event detection and the durable review queue. Runs while DiffMind is open or in the tray.')}
        actions={ov && (
          <Button variant={ov.paused ? 'primary' : 'secondary'} icon={ov.paused ? Play : Pause} onClick={toggleGlobal}>
            {ov.paused ? t('Resume all') : t('Pause all')}
          </Button>
        )}
      />
      <div className="px-6 pt-2">
        <Tabs value={tab} onChange={(v) => setParams({ tab: v })} tabs={[{ value: 'overview', label: t('Overview') }, { value: 'projects', label: t('Project rules') }, { value: 'queue', label: t('Job queue') }]} />
      </div>
      <div className="space-y-4 p-6">
        {tab === 'overview' && (
          !ov ? (loadError ? (
            <Card className="border-danger/40 p-4 text-[13px]">
              <div className="font-semibold text-danger">{t('Automation status could not be loaded')}</div>
              <div className="mt-1 text-dim">{loadError}</div>
              <div className="mt-2 text-xs text-faint">{t('If this mentions the database, quit DiffMind from the tray and start it again; it checks and repairs the database at startup.')}</div>
              <Button size="sm" className="mt-3" onClick={load}>{t('Retry')}</Button>
            </Card>
          ) : <Skeleton className="h-40" />) : (
            <>
              <div className="grid grid-cols-6 gap-3">
                <Stat label={t('Automated projects')} value={`${ov.automatedProjects}/${ov.activeProjects}`} icon={Settings2} />
                <Stat label={t('Pending')} value={ov.counts.pending} icon={Hourglass} />
                <Stat label={t('Running')} value={ov.counts.running} icon={Activity} tone="blue" />
                <Stat label={t('Awaiting approval')} value={ov.counts.awaitingApproval} icon={Clock} tone="warn" />
                <Stat label={t('Completed')} value={ov.counts.completed} icon={CircleCheck} tone="ok" />
                <Stat label={t('Failed')} value={ov.counts.failed} icon={CircleX} tone="danger" />
              </div>
              <div className="grid grid-cols-3 gap-4">
                <Card>
                  <CardHeader title={t('Synchronization')} />
                  <div className="space-y-2 px-4 py-3 text-[13px]">
                    <div className="flex justify-between"><span className="text-dim">{t('Status')}</span>{ov.paused ? <Badge tone="warn">{t('Paused')}</Badge> : <Badge tone="ok">{t('Running')}</Badge>}</div>
                    <div className="flex justify-between"><span className="text-dim">{t('Last sync')}</span><span>{timeAgo(ov.lastSyncAt)}</span></div>
                    <div className="flex justify-between"><span className="text-dim">{t('Next sync')}</span><span>{ov.nextSyncAt ? timeAgo(ov.nextSyncAt) : '—'}</span></div>
                  </div>
                </Card>
                <Card>
                  <CardHeader title={t('Hosting connections')} />
                  <div className="space-y-1.5 px-4 py-3 text-[13px]">
                    {ov.connections.length === 0 && <span className="text-xs text-faint">{t('None')}</span>}
                    {ov.connections.map((c) => (
                      <div key={c.id} className="flex items-center gap-2">
                        <Server className="size-3.5 text-faint" />
                        <PlatformBadge platform={c.platform} />
                        <span className="flex-1 truncate text-dim">{c.name}</span>
                        <Badge tone={c.status === 'connected' ? 'ok' : c.status.startsWith('error') ? 'danger' : 'neutral'}>{enumLabel(c.status)}</Badge>
                      </div>
                    ))}
                  </div>
                </Card>
                <Card>
                  <CardHeader title={t('AI providers')} />
                  <div className="space-y-1.5 px-4 py-3 text-[13px]">
                    {ov.providers.length === 0 && <span className="text-xs text-faint">{t('None')}</span>}
                    {ov.providers.map((p) => (
                      <div key={p.id} className="flex items-center gap-2">
                        <Bot className="size-3.5 text-faint" />
                        <span className="flex-1 truncate text-dim">{p.name}</span>
                        {!p.enabled && <Badge>{t('disabled')}</Badge>}
                        <LocalityBadge locality={p.locality} kind={p.kind} />
                      </div>
                    ))}
                  </div>
                </Card>
              </div>
            </>
          )
        )}
        {tab === 'projects' && (
          <Card className="overflow-hidden">
            {!ov ? <Skeleton className="m-4 h-24" /> : ov.projects.length === 0 ? (
              <EmptyState icon={Zap} title={t('No remote projects')} description={t('Import GitHub or GitLab repositories to automate their reviews.')} />
            ) : (
              <table className="w-full text-[13px]">
                <thead className="border-b border-line text-left text-[11px] uppercase tracking-wider text-faint">
                  <tr>
                    <th className="px-4 py-2 font-medium">{t('Project')}</th>
                    <th className="px-2 py-2 font-medium">{t('AI')}</th>
                    <th className="px-2 py-2 font-medium">{t('Interval')}</th>
                    <th className="px-2 py-2 font-medium">{t('Publishing')}</th>
                    <th className="px-2 py-2 font-medium">{t('Last / next poll')}</th>
                    <th className="px-2 py-2 font-medium">{t('Jobs')}</th>
                    <th className="px-4 py-2 text-right font-medium">{t('Actions')}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-line">
                  {ov.projects.map((pa) => (
                    <tr key={pa.project.id}>
                      <td className="px-4 py-2">
                        <div className="flex items-center gap-2">
                          <PlatformBadge platform={pa.project.platform} />
                          <Link to={`/projects/${pa.project.id}`} className="truncate text-fg hover:underline">{pa.project.namespace}/{pa.project.name}</Link>
                        </div>
                        {pa.lastError && <div className="mt-0.5 truncate text-[11px] text-danger">{pa.lastError}</div>}
                      </td>
                      <td className="px-2 py-2 text-dim">{pa.providerName || '—'}<div className="text-[11px] text-faint">{pa.model || t('default model')}</div></td>
                      <td className="px-2 py-2 text-dim">{pa.enabled ? `${pa.pollIntervalMinutes} ${t('min')}` : <Badge>{t('off')}</Badge>}</td>
                      <td className="px-2 py-2"><Badge tone={pa.publishMode === 'manual' ? 'neutral' : 'warn'}>{labelize(pa.publishMode)}</Badge></td>
                      <td className="px-2 py-2 text-[11px] text-faint">{timeAgo(pa.lastPolledAt)} / {pa.nextPollAt ? timeAgo(pa.nextPollAt) : '—'}</td>
                      <td className="px-2 py-2 text-[11px] text-dim">{t('{a} queued · {b} approval · {c} failed', { a: pa.counts.pending, b: pa.counts.awaitingApproval, c: pa.counts.failed })}</td>
                      <td className="px-4 py-2">
                        <div className="flex justify-end gap-1">
                          {pa.enabled && (
                            <Button size="sm" icon={pa.paused ? Play : Pause} onClick={async () => { await attempt(() => api.setProjectPaused(pa.project.id, !pa.paused)); load(); }}>
                              {pa.paused ? t('Resume') : t('Pause')}
                            </Button>
                          )}
                          <Button size="sm" icon={RefreshCw} onClick={async () => { const r = await attempt(() => api.pollNow(pa.project.id), t('Poll failed')); if (r) toast.success(t('Polled'), t('{a} requests · {b} new jobs', { a: r.requestsSeen, b: r.jobsCreated })); load(); }}>{t('Poll now')}</Button>
                          <Link to={`/projects/${pa.project.id}`}><Button size="sm" icon={Settings2}>{t('Edit')}</Button></Link>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </Card>
        )}
        {tab === 'queue' && <JobQueue projects={projects} providers={providers} />}
      </div>
    </div>
  );
}
