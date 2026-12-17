import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Folder, FolderOpen, GitBranch, GitCommit, Sparkles, Loader2, Square, Eye, WifiOff } from 'lucide-react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Badge, Button, Card, CardHeader, EmptyState, PageHeader, Select, Segmented, Skeleton } from '@/components/common/ui';
import { DiffViewer } from '@/components/diff/DiffViewer';
import { StartReviewDialog } from '@/components/review/StartReviewDialog';
import { timeAgo, cn } from '@/utils/format';
import { t } from '@/i18n';

export function LocalRepos() {
  const navigate = useNavigate();
  const { projects, refreshProjects } = useApp();
  const locals = projects.filter((p) => p.platform === 'local');
  const [selId, setSelId] = useState(locals[0]?.id || null);
  const sel = locals.find((p) => p.id === selId);
  const [info, setInfo] = useState(null);
  const [modeKind, setModeKind] = useState('uncommitted');
  const [base, setBase] = useState(null);
  const [head, setHead] = useState(null);
  const [commit, setCommit] = useState(null);
  const [diff, setDiff] = useState(null);
  const [viewMode, setViewMode] = useState('unified');
  const [dialog, setDialog] = useState(false);
  const [run, setRun] = useState(null);
  const runRef = useRef(null);
  runRef.current = run;

  useEffect(() => {
    if (!sel) return;
    setInfo(null);
    api.localRepoInfo(sel.localPath).then((i) => {
      setInfo(i);
      setBase(sel.defaultBranch && i.branches.includes('main') ? 'main' : i.branches[0] || null);
      setHead(i.currentBranch);
      setCommit(i.recentCommits[0]?.sha || null);
    }).catch((e) => toast.error(t('Could not open repository'), e));
  }, [selId]); // eslint-disable-line react-hooks/exhaustive-deps

  const mode = modeKind === 'branches' ? { kind: 'branches', base, head } : modeKind === 'commit' ? { kind: 'commit', sha: commit } : { kind: modeKind };
  useEffect(() => {
    if (!sel || !info) return;
    if (modeKind === 'branches' && (!base || !head)) return;
    if (modeKind === 'commit' && !commit) return;
    setDiff(null);
    api.localDiff(sel.localPath, mode).then(setDiff).catch((e) => { setDiff({ files: [] }); toast.error(t('Diff failed'), e); });
  }, [info, modeKind, base, head, commit]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const offs = [
      onEvent(EVENTS.reviewProgress, (p) => { const r = runRef.current; if (r) setRun({ ...r, messages: [...r.messages, p.message].slice(-6) }); }),
      onEvent(EVENTS.reviewCompleted, (p) => {
        const r = runRef.current;
        if (!r || p.runId !== r.id) return;
        setRun(null);
        if (p.status === 'completed') navigate(`/reviews/${p.executionId}`);
      }),
    ];
    return () => offs.forEach((o) => o());
  }, [navigate]);

  const add = async () => {
    const path = await openDialog({ directory: true, multiple: false, title: t('Select a Git repository folder') });
    if (!path) return;
    const p = await attempt(() => api.addLocalProject(path), t('Not a Git repository'));
    if (p) { await refreshProjects(); setSelId(p.id); toast.success(t('Repository added'), p.name); }
  };

  return (
    <div>
      <PageHeader icon={Folder} title={t('Local repositories')} description={t('Review uncommitted, staged, commit or branch changes without any GitHub/GitLab connection. DiffMind never modifies your files.')} actions={<Button variant="primary" icon={FolderOpen} onClick={add}>{t('Add repository')}</Button>} />
      {locals.length === 0 ? (
        <div className="p-6"><Card><EmptyState icon={Folder} title={t('No local repositories')} description={t('Select a folder containing a Git repository. With a verified local model (Ollama, LM Studio) reviews work fully offline.')} action={<Button variant="primary" icon={FolderOpen} onClick={add}>{t('Add repository')}</Button>} /></Card></div>
      ) : (
        <div className="space-y-4 p-6">
          <div className="flex flex-wrap items-center gap-2">
            <Select className="w-72" value={selId} onChange={setSelId} options={locals.map((p) => ({ value: p.id, label: p.name }))} />
            <Segmented value={modeKind} onChange={setModeKind} options={[{ value: 'uncommitted', label: t('Uncommitted') }, { value: 'staged', label: t('Staged') }, { value: 'commit', label: t('Commit'), icon: GitCommit }, { value: 'branches', label: t('Branches'), icon: GitBranch }]} />
            {modeKind === 'branches' && info && (
              <>
                <Select className="w-44" value={base} onChange={setBase} options={[...info.branches, ...info.remoteBranches].map((b) => ({ value: b, label: `base: ${b}` }))} />
                <Select className="w-44" value={head} onChange={setHead} options={[...info.branches, ...info.remoteBranches].map((b) => ({ value: b, label: `head: ${b}` }))} />
              </>
            )}
            {modeKind === 'commit' && info && (
              <Select className="w-96" value={commit} onChange={setCommit} options={info.recentCommits.map((c) => ({ value: c.sha, label: `${c.sha.slice(0, 8)} · ${c.summary}` }))} />
            )}
            <div className="ml-auto flex gap-2">
              <Segmented value={viewMode} onChange={setViewMode} options={[{ value: 'unified', label: t('Unified') }, { value: 'split', label: t('Split') }]} />
              <Button variant="primary" icon={Sparkles} disabled={!diff?.files?.length || !!run} onClick={() => setDialog(true)}>{t('Review changes')}</Button>
            </div>
          </div>
          {info && (
            <div className="flex flex-wrap gap-2 text-[11px]">
              <Badge icon={GitBranch}>{info.currentBranch || 'detached HEAD'}</Badge>
              <Badge>{info.path}</Badge>
              {info.hasUncommitted && <Badge tone="warn">{t('uncommitted changes')}</Badge>}
              {info.hasStaged && <Badge tone="blue">{t('staged changes')}</Badge>}
              <Badge icon={WifiOff}>{t('works offline with local models')}</Badge>
            </div>
          )}
          {run && (
            <div className="flex items-start gap-3 rounded-lg border border-accent-2/30 bg-accent-2/8 px-4 py-3">
              <Loader2 className="mt-0.5 size-4 animate-spin text-accent-2" />
              <div className="flex-1 text-xs">{run.messages.map((m, i) => <div key={i} className="text-dim">{m}</div>)}</div>
              <Button size="sm" variant="ghost" icon={Square} onClick={() => api.cancelReview(run.id)}>{t('Cancel')}</Button>
            </div>
          )}
          <div className="grid grid-cols-[1fr_280px] gap-4">
            <div>{diff === null ? <Skeleton className="h-80" /> : diff.files.length === 0 ? <Card><EmptyState icon={GitCommit} title={t('No changes')} description={t('Nothing to review for this selection.')} /></Card> : <DiffViewer diff={diff} mode={viewMode} />}</div>
            <RecentLocalReviews projectId={selId} />
          </div>
        </div>
      )}
      {sel && (
        <StartReviewDialog
          open={dialog}
          onClose={() => setDialog(false)}
          projectId={sel.id}
          title={t('Review local changes')}
          onStart={async (overrides) => {
            const id = await api.startLocalReview(sel.id, mode, overrides);
            setRun({ id, messages: [t('Preparing local diff…')] });
            return id;
          }}
        />
      )}
    </div>
  );
}

function RecentLocalReviews({ projectId }) {
  const navigate = useNavigate();
  const [items, setItems] = useState([]);
  useEffect(() => {
    if (projectId) api.listExecutions({ projectId, limit: 15 }).then(setItems).catch(() => {});
  }, [projectId]);
  return (
    <Card className="h-fit">
      <CardHeader title={t('Recent local reviews')} />
      {items.length === 0 ? <div className="px-4 py-5 text-xs text-faint">{t('None yet.')}</div> : items.map((e) => (
        <button key={e.id} onClick={() => navigate(`/reviews/${e.id}`)} className={cn('flex w-full items-center gap-2 border-b border-line px-3 py-2 text-left text-xs last:border-0 hover:bg-panel-2')}>
          <Eye className="size-3.5 text-faint" />
          <span className="flex-1 truncate text-dim">{e.requestTitle}</span>
          <span className="text-faint">{e.findingCount} · {timeAgo(e.startedAt)}</span>
        </button>
      ))}
    </Card>
  );
}
