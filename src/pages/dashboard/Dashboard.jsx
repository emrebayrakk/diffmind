import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { LayoutDashboard, GitPullRequest, Bug, Send, Zap, CircleCheck, Circle, ArrowRight, Activity, AlertTriangle } from 'lucide-react';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp } from '@/stores/appStore';
import { Card, CardHeader, Skeleton, Stat, EmptyState, Button } from '@/components/common/ui';
import { StatusBadge, PlatformBadge, SEVERITY_DOT } from '@/components/common/domain';
import { timeAgo, labelize, cn } from '@/utils/format';
import { t } from '@/i18n';

function SetupChecklist({ connections, providers, projects }) {
  const steps = [
    { done: connections.length > 0, label: t('Connect GitHub or GitLab'), to: '/settings?tab=connections' },
    { done: providers.length > 0, label: t('Add an AI provider (CLI, API or local model)'), to: '/ai' },
    { done: projects.length > 0, label: t('Import a repository as a project'), to: '/projects' },
    { done: false, label: t('Configure review profile & automation for a project'), to: projects[0] ? `/projects/${projects[0].id}` : '/projects' },
  ];
  if (steps.slice(0, 3).every((s) => s.done)) return null;
  return (
    <Card className="overflow-hidden">
      <CardHeader title={t('Get started')} description={t('Everything runs on this computer. Credentials stay in your OS credential store.')} />
      <div className="divide-y divide-line">
        {steps.map((s) => (
          <Link key={s.label} to={s.to} className="flex items-center gap-3 px-4 py-2.5 text-[13px] hover:bg-panel-2">
            {s.done ? <CircleCheck className="size-4 text-ok" /> : <Circle className="size-4 text-faint" />}
            <span className={cn(s.done ? 'text-faint line-through' : 'text-fg')}>{s.label}</span>
            <ArrowRight className="ml-auto size-3.5 text-faint" />
          </Link>
        ))}
      </div>
    </Card>
  );
}

export function Dashboard() {
  const { connections, providers, projects } = useApp();
  const [stats, setStats] = useState(null);
  const [overview, setOverview] = useState(null);
  const [recent, setRecent] = useState(null);
  const [audit, setAudit] = useState([]);

  const load = () => {
    api.statistics().then(setStats).catch(() => {});
    api.automationOverview().then(setOverview).catch(() => {});
    api.listExecutions({ limit: 8 }).then(setRecent).catch(() => setRecent([]));
    api.auditLog(null, 12).then(setAudit).catch(() => {});
  };
  useEffect(() => {
    load();
    const offs = [onEvent(EVENTS.reviewCompleted, load), onEvent(EVENTS.jobUpdated, load)];
    return () => offs.forEach((o) => o());
  }, []);

  const maxDaily = Math.max(1, ...(stats?.recentDaily || []).map(([, n]) => n));
  return (
    <div>
      <div className="px-6 pt-6">
        <div className="surface relative overflow-hidden px-6 py-6">
          <div className="accent-grad pointer-events-none absolute -right-24 -top-24 size-72 rounded-full opacity-[0.12] blur-3xl" />
          <div className="relative flex flex-wrap items-center justify-between gap-4">
            <div>
              <div className="text-[10px] font-semibold uppercase tracking-[0.14em] text-faint">{t('Overview')}</div>
              <h1 className="mt-1 text-[26px] font-semibold tracking-tight text-fg">
                <span className="text-grad">DiffMind</span> · {t('Local review activity across all your projects')}
              </h1>
              <p className="mt-1.5 max-w-2xl text-[13px] text-faint">{t('Everything runs on this computer. Credentials stay in your OS credential store.')}</p>
            </div>
            <div className="flex items-center gap-2">
              <Link to="/projects"><Button>{t('Import repositories')}</Button></Link>
              <Link to="/requests?platform=github"><Button variant="primary">{t('Browse requests')}</Button></Link>
            </div>
          </div>
        </div>
      </div>
      <div className="space-y-5 p-6">
        <SetupChecklist connections={connections} providers={providers} projects={projects} />
        <div className="grid grid-cols-4 gap-3">
          {stats ? (
            <>
              <Stat label={t('Reviews run')} value={stats.executions} icon={GitPullRequest} sub={t('{a} completed · {b} failed', { a: stats.completed, b: stats.failed })} />
              <Stat label={t('Findings')} value={stats.findings} icon={Bug} tone="warn" />
              <Stat label={t('Comments published')} value={stats.published} icon={Send} tone="accent" />
              <Stat label={t('Pending approval')} value={overview?.counts.awaitingApproval ?? 0} icon={Zap} tone="blue" sub={t('{a} queued · {b} running', { a: overview?.counts.pending ?? 0, b: overview?.counts.running ?? 0 })} />
            </>
          ) : (
            [0, 1, 2, 3].map((i) => <Skeleton key={i} className="h-[86px] rounded-lg" />)
          )}
        </div>

        <div className="grid grid-cols-3 gap-4">
          <Card className="col-span-2">
            <CardHeader title={t('Recent reviews')} actions={<Link to="/reviews" className="text-xs text-accent-2 hover:underline">{t('View all')}</Link>} />
            {recent === null ? (
              <div className="space-y-2 p-4">{[0, 1, 2].map((i) => <Skeleton key={i} className="h-10" />)}</div>
            ) : recent.length === 0 ? (
              <EmptyState icon={GitPullRequest} title={t('No reviews yet')} description={t('Open a pull request or merge request and start an AI review, or enable automation on a project.')} action={<Link to="/requests?platform=github"><Button size="sm">{t('Browse requests')}</Button></Link>} />
            ) : (
              <div className="divide-y divide-line">
                {recent.map((e) => (
                  <Link key={e.id} to={`/reviews/${e.id}`} className="flex items-center gap-3 px-4 py-2.5 hover:bg-panel-2">
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[13px] text-fg">
                        {e.requestNumber ? <span className="text-faint">#{e.requestNumber} </span> : null}
                        {e.requestTitle || t('Local review')}
                      </div>
                      <div className="mt-0.5 truncate text-[11px] text-faint">
                        {e.projectName} · {e.models.join(', ')} · {timeAgo(e.startedAt)}
                      </div>
                    </div>
                    <span className="text-xs tabular-nums text-dim">{t('{n} findings', { n: e.findingCount })}</span>
                    <StatusBadge status={e.status} />
                  </Link>
                ))}
              </div>
            )}
          </Card>

          <div className="space-y-4">
            <Card>
              <CardHeader title={t('Automation')} actions={<Link to="/automation" className="text-xs text-accent-2 hover:underline">{t('Open')}</Link>} />
              <div className="space-y-2 px-4 py-3 text-[13px]">
                <Row label={t('Status')} value={overview ? (overview.paused ? <span className="text-warn">{t('Paused')}</span> : <span className="text-ok">{t('Running')}</span>) : '—'} />
                <Row label={t('Automated projects')} value={overview ? `${overview.automatedProjects} / ${overview.activeProjects}` : '—'} />
                <Row label={t('Last sync')} value={timeAgo(overview?.lastSyncAt)} />
                <Row label={t('Next sync')} value={overview?.nextSyncAt ? timeAgo(overview.nextSyncAt) : '—'} />
                <p className="pt-1 text-[11px] leading-relaxed text-faint">{t('Automation runs while DiffMind is open or in the system tray. It cannot run while the app is fully closed.')}</p>
              </div>
            </Card>
            <Card>
              <CardHeader title={t('Reviews · last 14 days')} />
              <div className="flex h-24 items-end gap-1 px-4 py-3">
                {(stats?.recentDaily || []).length === 0 && <span className="m-auto text-xs text-faint">{t('No activity')}</span>}
                {(stats?.recentDaily || []).map(([d, n]) => (
                  <div key={d} title={`${d}: ${n}`} className="flex-1 rounded-t bg-accent/70" style={{ height: `${(n / maxDaily) * 100}%` }} />
                ))}
              </div>
            </Card>
          </div>
        </div>

        <div className="grid grid-cols-3 gap-4">
          <Card>
            <CardHeader title={t('Findings by severity')} />
            <div className="space-y-1.5 px-4 py-3">
              {['critical', 'high', 'medium', 'low', 'informational'].map((s) => {
                const n = stats?.bySeverity?.find(([k]) => k === s)?.[1] || 0;
                return (
                  <div key={s} className="flex items-center gap-2 text-xs">
                    <span className={cn('size-2 rounded-full', SEVERITY_DOT[s])} />
                    <span className="w-24 text-dim">{labelize(s)}</span>
                    <div className="h-1.5 flex-1 overflow-hidden rounded bg-panel-2">
                      <div className={cn('h-full', SEVERITY_DOT[s])} style={{ width: `${stats?.findings ? (n / stats.findings) * 100 : 0}%` }} />
                    </div>
                    <span className="w-8 text-right tabular-nums text-fg">{n}</span>
                  </div>
                );
              })}
            </div>
          </Card>
          <Card>
            <CardHeader title={t('Top categories')} />
            <div className="space-y-1 px-4 py-3 text-xs">
              {(stats?.byCategory || []).slice(0, 6).map(([k, n]) => (
                <div key={k} className="flex justify-between">
                  <span className="text-dim">{labelize(k)}</span>
                  <span className="tabular-nums text-fg">{n}</span>
                </div>
              ))}
              {!stats?.byCategory?.length && <span className="text-faint">{t('No findings yet')}</span>}
            </div>
          </Card>
          <Card>
            <CardHeader title={t('Recent activity')} />
            <div className="max-h-48 space-y-1.5 overflow-y-auto px-4 py-3">
              {audit.length === 0 && <span className="text-xs text-faint">{t('Nothing yet')}</span>}
              {audit.map((a) => (
                <div key={a.id} className="flex items-center gap-2 text-[11px]">
                  {a.action.includes('fail') || a.action.includes('deleted') ? <AlertTriangle className="size-3 text-warn" /> : <Activity className="size-3 text-faint" />}
                  <span className="flex-1 truncate text-dim">{labelize(a.action.replace('.', ' · '))}</span>
                  <span className="text-faint">{timeAgo(a.ts)}</span>
                </div>
              ))}
            </div>
          </Card>
        </div>

        {projects.length > 0 && (
          <Card>
            <CardHeader title={t('Projects')} actions={<Link to="/projects" className="text-xs text-accent-2 hover:underline">{t('Manage')}</Link>} />
            <div className="grid grid-cols-3 gap-px bg-line">
              {projects.slice(0, 6).map((p) => {
                const pa = overview?.projects.find((x) => x.project.id === p.id);
                return (
                  <Link key={p.id} to={`/projects/${p.id}`} className="bg-panel px-4 py-3 hover:bg-panel-2">
                    <div className="flex items-center gap-2">
                      <PlatformBadge platform={p.platform} />
                      <span className="truncate text-[13px] font-medium text-fg">{p.name}</span>
                    </div>
                    <div className="mt-1 text-[11px] text-faint">{pa ? (pa.enabled ? (pa.paused ? t('Automation paused') : t('Polling every {n} min', { n: pa.pollIntervalMinutes })) : t('Automation off')) : p.platform === 'local' ? t('Local repository') : t('Automation off')}</div>
                  </Link>
                );
              })}
            </div>
          </Card>
        )}
      </div>
    </div>
  );
}

function Row({ label, value }) {
  return (
    <div className="flex items-center justify-between">
      <span className="text-dim">{label}</span>
      <span className="text-fg">{value}</span>
    </div>
  );
}
