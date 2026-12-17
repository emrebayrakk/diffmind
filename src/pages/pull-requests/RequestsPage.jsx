import { useEffect, useMemo, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { GitPullRequest, GitMerge, RefreshCw, Search, CircleDot, GitBranch } from 'lucide-react';
import { api } from '@/services/api';
import { useApp, attempt } from '@/stores/appStore';
import { Badge, Button, Card, EmptyState, Input, PageHeader, Select, Segmented, Skeleton } from '@/components/common/ui';
import { PlatformBadge, StatusBadge } from '@/components/common/domain';
import { timeAgo, cn } from '@/utils/format';
import { t } from '@/i18n';

const QUICK = () => [
  ['all', t('All')],
  ['draft', t('Draft')],
  ['ready', t('Ready for review')],
  ['assigned', t('Assigned to me')],
  ['mine', t('Created by me')],
  ['requested', t('Review requested')],
  ['recent', t('Recently updated')],
  ['unreviewed', t('Not reviewed')],
];

export function RequestsPage() {
  const [params, setParams] = useSearchParams();
  const platform = params.get('platform') || 'github';
  const { projects, connections } = useApp();
  const scoped = projects.filter((p) => p.platform === platform);
  const projectId = params.get('project') || 'all';
  const [state, setState] = useState('open');
  const [quick, setQuick] = useState('all');
  const [q, setQ] = useState('');
  const [items, setItems] = useState(null);
  const [refreshing, setRefreshing] = useState(false);
  const isGl = platform === 'gitlab';

  const load = async () => {
    const pid = projectId === 'all' ? null : projectId;
    const list = await api.listRequests(pid, state).catch(() => []);
    setItems(list.filter((r) => scoped.some((p) => p.id === r.projectId)));
  };
  useEffect(() => {
    setItems(null);
    load();
  }, [platform, projectId, state, projects.length]); // eslint-disable-line react-hooks/exhaustive-deps

  const refresh = async () => {
    setRefreshing(true);
    const targets = projectId === 'all' ? scoped : scoped.filter((p) => p.id === projectId);
    for (const p of targets) await attempt(() => api.refreshRequests(p.id, state), t('Could not refresh {name}', { name: p.name }));
    setRefreshing(false);
    load();
  };

  const me = (pid) => {
    const proj = projects.find((p) => p.id === pid);
    return connections.find((c) => c.id === proj?.connectionId)?.username;
  };
  const filtered = useMemo(() => {
    const dayAgo = Date.now() - 86400000 * 2;
    return (items || []).filter(({ request: r, projectId: pid, lastReviewedSha }) => {
      if (q && !`${r.title} ${r.number} ${r.author} ${r.sourceBranch}`.toLowerCase().includes(q.toLowerCase())) return false;
      const user = me(pid);
      switch (quick) {
        case 'draft': return r.draft;
        case 'ready': return !r.draft && r.state === 'open';
        case 'assigned': return user && r.assignees.includes(user);
        case 'mine': return user && r.author === user;
        case 'requested': return user && r.reviewers.includes(user);
        case 'recent': return new Date(r.updatedAt).getTime() > dayAgo;
        case 'unreviewed': return lastReviewedSha !== r.headSha;
        default: return true;
      }
    });
  }, [items, quick, q]); // eslint-disable-line react-hooks/exhaustive-deps

  const Icon = isGl ? GitMerge : GitPullRequest;
  return (
    <div>
      <PageHeader
        icon={Icon}
        title={isGl ? t('Merge requests') : t('Pull requests')}
        description={t('Synchronized from {platform} through DiffMind’s local Rust services.', { platform: isGl ? 'GitLab' : 'GitHub' })}
        actions={<Button icon={RefreshCw} loading={refreshing} onClick={refresh} disabled={!scoped.length}>{t('Refresh from {platform}', { platform: isGl ? 'GitLab' : 'GitHub' })}</Button>}
      />
      <div className="space-y-3 px-6 pt-4">
        <div className="flex flex-wrap items-center gap-2">
          <Select className="w-64" value={projectId === 'all' ? null : projectId} onChange={(v) => setParams(v ? { platform, project: v } : { platform })} placeholder={t('All projects')} options={scoped.map((p) => ({ value: p.id, label: `${p.namespace}/${p.name}` }))} />
          <Segmented value={state} onChange={setState} options={[{ value: 'open', label: isGl ? t('Opened') : t('Open') }, { value: 'closed', label: t('Closed') }, { value: 'merged', label: t('Merged') }, { value: 'all', label: t('All') }]} />
          <div className="relative ml-auto w-64">
            <Search className="absolute left-2.5 top-2 size-4 text-faint" />
            <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('Search title, author, branch…')} className="pl-8" />
          </div>
        </div>
        <div className="flex flex-wrap gap-1">
          {QUICK().map(([v, l]) => (
            <button key={v} onClick={() => setQuick(v)} className={cn('h-6 rounded-full border px-2.5 text-[11px] transition-colors', quick === v ? 'border-accent-2 bg-accent-2/10 text-fg' : 'border-line text-faint hover:text-dim')}>
              {l}
            </button>
          ))}
        </div>
      </div>
      <div className="p-6 pt-4">
        <Card className="overflow-hidden">
          {scoped.length === 0 ? (
            <EmptyState icon={Icon} title={t('No {platform} projects', { platform: isGl ? 'GitLab' : 'GitHub' })} description={t('Import repositories to see their requests here.')} action={<Link to="/projects"><Button size="sm" variant="primary">{t('Import repositories')}</Button></Link>} />
          ) : items === null ? (
            <div className="space-y-2 p-4">{[0, 1, 2, 3].map((i) => <Skeleton key={i} className="h-12" />)}</div>
          ) : filtered.length === 0 ? (
            <EmptyState icon={Icon} title={t('Nothing here')} description={items.length === 0 ? t('No synchronized requests yet. Use "Refresh" to fetch them.') : t('No requests match the current filters.')} />
          ) : (
            <div className="divide-y divide-line">
              {filtered.map(({ id, projectId: pid, request: r, lastReviewStatus, lastReviewedSha }) => {
                const proj = projects.find((p) => p.id === pid);
                const reviewedCurrent = lastReviewedSha && lastReviewedSha === r.headSha;
                return (
                  <Link key={id} to={`/requests/${pid}/${r.number}`} className="flex items-center gap-3 px-4 py-3 hover:bg-panel-2">
                    <CircleDot className={cn('size-4 shrink-0', r.state === 'open' ? (r.draft ? 'text-faint' : 'text-ok') : r.state === 'merged' ? 'text-[#a371f7]' : 'text-danger')} />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[13px] font-medium text-fg">{r.title}</span>
                        {r.draft && <Badge>{t('Draft')}</Badge>}
                        {r.labels.slice(0, 3).map((l) => <Badge key={l} tone="blue">{l}</Badge>)}
                      </div>
                      <div className="mt-0.5 flex items-center gap-1.5 truncate text-[11px] text-faint">
                        <span>{isGl ? '!' : '#'}{r.number}</span>·<span>{proj?.namespace}/{proj?.name}</span>·<span>{r.author}</span>·
                        <GitBranch className="size-3" />
                        <span className="font-mono">{r.sourceBranch} → {r.targetBranch}</span>·<span>{t('updated')} {timeAgo(r.updatedAt)}</span>
                      </div>
                    </div>
                    <PlatformBadge platform={platform} />
                    {lastReviewStatus ? (
                      <span className="flex items-center gap-1.5">
                        <StatusBadge status={lastReviewStatus} />
                        {!reviewedCurrent && lastReviewedSha && <Badge tone="warn">{t('new commits')}</Badge>}
                      </span>
                    ) : (
                      <Badge>{t('Not reviewed')}</Badge>
                    )}
                  </Link>
                );
              })}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
