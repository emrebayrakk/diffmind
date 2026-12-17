import { useEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { Sparkles, ExternalLink, ListPlus, GitBranch, MessageSquare, FileCode, History, Columns2, Rows3, Square, CheckCircle2, Loader2 } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, EmptyState, PageHeader, Segmented, Skeleton, Tabs } from '@/components/common/ui';
import { PlatformBadge, StatusBadge } from '@/components/common/domain';
import { DiffViewer } from '@/components/diff/DiffViewer';
import { StartReviewDialog } from '@/components/review/StartReviewDialog';
import { shortSha, timeAgo, labelize, enumLabel } from '@/utils/format';
import { t } from '@/i18n';

export function RequestDetail() {
  const { projectId, number } = useParams();
  const navigate = useNavigate();
  const { projects } = useApp();
  const project = projects.find((p) => p.id === projectId);
  const [detail, setDetail] = useState(null);
  const [error, setError] = useState(null);
  const [tab, setTab] = useState('files');
  const [mode, setMode] = useState('unified');
  const [executions, setExecutions] = useState([]);
  const [dialog, setDialog] = useState(false);
  const [run, setRun] = useState(null); // { id, messages: [] }
  const runRef = useRef(null);
  runRef.current = run;

  useEffect(() => {
    setDetail(null);
    setError(null);
    api.requestDetail(projectId, Number(number)).then(setDetail).catch(setError);
    api.listExecutions({ projectId, requestNumber: Number(number) }).then(setExecutions).catch(() => {});
  }, [projectId, number]);

  useEffect(() => {
    const offs = [
      onEvent(EVENTS.reviewProgress, (p) => {
        const r = runRef.current;
        if (r && (p.executionId === r.executionId || !r.executionId)) setRun({ ...r, executionId: r.executionId || p.executionId, messages: [...r.messages, p.message].slice(-8) });
      }),
      onEvent(EVENTS.reviewCompleted, (p) => {
        const r = runRef.current;
        if (!r || p.runId !== r.id) return;
        setRun(null);
        if (p.status === 'completed' && p.executionId) {
          toast.success(t('Review completed'));
          navigate(`/reviews/${p.executionId}`);
        }
      }),
    ];
    return () => offs.forEach((o) => o());
  }, [navigate]);

  const isGl = project?.platform === 'gitlab';
  const r = detail?.request;
  return (
    <div>
      <PageHeader
        title={
          r ? (
            <span className="flex items-center gap-2">
              <PlatformBadge platform={project.platform} />
              <span className="text-faint">{isGl ? '!' : '#'}{r.number}</span> {r.title}
            </span>
          ) : (
            t('Loading…')
          )
        }
        description={r && (
          <span className="flex items-center gap-1.5">
            {project.namespace}/{project.name} · {r.author} · <GitBranch className="size-3" /> <span className="font-mono">{r.sourceBranch} → {r.targetBranch}</span> · {t('head')} <span className="font-mono">{shortSha(r.headSha)}</span>
          </span>
        )}
        actions={
          r && (
            <>
              <Button icon={ExternalLink} onClick={() => openUrl(r.webUrl)}>{t('Open on {platform}', { platform: isGl ? 'GitLab' : 'GitHub' })}</Button>
              <Button icon={ListPlus} onClick={async () => { const j = await attempt(() => api.queueReview(projectId, r.number, false), t('Could not queue')); if (j !== undefined) toast.info(j ? t('Queued in automation') : t('Already reviewed with this configuration'), j ? t('See Automation → Job queue') : t('Use "Start AI review" to force a new review.')); }}>
                {t('Queue')}
              </Button>
              <Button variant="primary" icon={Sparkles} disabled={!!run} onClick={() => setDialog(true)}>{t('Start AI review')}</Button>
            </>
          )
        }
      />
      {run && (
        <div className="mx-6 mt-4 flex items-start gap-3 rounded-lg border border-accent-2/30 bg-accent-2/8 px-4 py-3">
          <Loader2 className="mt-0.5 size-4 animate-spin text-accent-2" />
          <div className="min-w-0 flex-1 text-xs">
            <div className="text-[13px] font-medium text-fg">{t('AI review running…')}</div>
            {run.messages.map((m, i) => <div key={i} className="truncate text-dim">{m}</div>)}
          </div>
          <Button size="sm" variant="ghost" icon={Square} onClick={() => api.cancelReview(run.id)}>{t('Cancel')}</Button>
        </div>
      )}
      {error ? (
        <div className="p-6"><Card><EmptyState title={t('Could not load request')} description={error.message} /></Card></div>
      ) : !detail ? (
        <div className="space-y-3 p-6"><Skeleton className="h-24" /><Skeleton className="h-80" /></div>
      ) : (
        <>
          <div className="grid grid-cols-4 gap-3 px-6 pt-4">
            <Info label={t('State')} value={<span className="flex items-center gap-1.5">{labelize(r.state)}{r.draft && <Badge>{t('Draft')}</Badge>}</span>} />
            <Info label={t('Changes')} value={<span><span className="text-ok">+{detail.diff.files.reduce((n, f) => n + f.additions, 0)}</span> <span className="text-danger">−{detail.diff.files.reduce((n, f) => n + f.deletions, 0)}</span> · {t('{n} files', { n: detail.diff.files.length })}</span>} />
            <Info label={t('Reviewers')} value={r.reviewers.join(', ') || '—'} />
            <Info label={t('Labels')} value={r.labels.length ? <span className="flex flex-wrap gap-1">{r.labels.map((l) => <Badge key={l} tone="blue">{l}</Badge>)}</span> : '—'} />
          </div>
          <div className="flex items-center justify-between px-6 pt-3">
            <Tabs
              value={tab}
              onChange={setTab}
              className="flex-1"
              tabs={[
                { value: 'files', label: t('Files'), icon: FileCode, count: detail.diff.files.length },
                { value: 'comments', label: t('Existing comments'), icon: MessageSquare, count: detail.comments.length },
                { value: 'reviews', label: t('AI reviews'), icon: History, count: executions.length },
                { value: 'description', label: t('Description') },
              ]}
            />
            {tab === 'files' && <Segmented value={mode} onChange={setMode} options={[{ value: 'unified', label: t('Unified'), icon: Rows3 }, { value: 'split', label: t('Split'), icon: Columns2 }]} />}
          </div>
          <div className="p-6 pt-4">
            {tab === 'files' && <DiffViewer diff={detail.diff} mode={mode} />}
            {tab === 'description' && <Card className="whitespace-pre-wrap p-4 text-[13px] leading-relaxed text-dim">{r.description || t('No description.')}</Card>}
            {tab === 'comments' && (
              <Card className="divide-y divide-line">
                {detail.comments.length === 0 && <EmptyState icon={MessageSquare} title={t('No comments yet')} />}
                {detail.comments.map((c) => (
                  <div key={c.id + c.kind} className="px-4 py-3">
                    <div className="flex items-center gap-2 text-[11px] text-faint">
                      <span className="font-medium text-fg">{c.author}</span>
                      <Badge>{enumLabel(c.kind)}</Badge>
                      {c.path && <span className="font-mono">{c.path}{c.line ? `:${c.line}` : ''}</span>}
                      {c.resolved != null && <Badge tone={c.resolved ? 'ok' : 'warn'}>{c.resolved ? 'resolved' : 'unresolved'}</Badge>}
                      <span className="ml-auto">{timeAgo(c.createdAt)}</span>
                    </div>
                    <p className="mt-1.5 whitespace-pre-wrap text-[13px] text-dim">{c.body}</p>
                  </div>
                ))}
              </Card>
            )}
            {tab === 'reviews' && (
              <Card className="divide-y divide-line">
                {executions.length === 0 && <EmptyState icon={History} title={t('No AI reviews yet')} action={<Button variant="primary" icon={Sparkles} onClick={() => setDialog(true)}>{t('Start AI review')}</Button>} />}
                {executions.map((e) => (
                  <Link key={e.id} to={`/reviews/${e.id}`} className="flex items-center gap-3 px-4 py-2.5 text-[13px] hover:bg-panel-2">
                    {e.headSha === r.headSha ? <CheckCircle2 className="size-4 text-ok" /> : <History className="size-4 text-faint" />}
                    <span className="font-mono text-xs text-faint">{shortSha(e.headSha)}</span>
                    <span className="flex-1 truncate text-dim">{e.models.join(', ')} · {labelize(e.source)}</span>
                    <span className="text-xs text-faint">{t('{n} findings', { n: e.findingCount })} · {timeAgo(e.startedAt)}</span>
                    <StatusBadge status={e.status} />
                  </Link>
                ))}
              </Card>
            )}
          </div>
        </>
      )}
      <StartReviewDialog
        open={dialog}
        onClose={() => setDialog(false)}
        projectId={projectId}
        onStart={async (overrides) => {
          const id = await api.startReview(projectId, Number(number), overrides);
          setRun({ id, executionId: null, messages: [t('Fetching diff and context…')] });
          return id;
        }}
      />
    </div>
  );
}

function Info({ label, value }) {
  return (
    <Card className="px-3 py-2">
      <div className="text-[11px] text-faint">{label}</div>
      <div className="mt-0.5 truncate text-[13px] text-fg">{value}</div>
    </Card>
  );
}
