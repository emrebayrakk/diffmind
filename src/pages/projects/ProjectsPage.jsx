import { useMemo, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { FolderGit2, Plus, Search, Star, Lock, Globe, RefreshCw, Download } from 'lucide-react';
import { api } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Button, Card, EmptyState, Input, PageHeader, Select, Tabs, Badge, Spinner } from '@/components/common/ui';
import { Modal } from '@/components/common/Dialog';
import { PlatformBadge } from '@/components/common/domain';
import { timeAgo, cn } from '@/utils/format';
import { t } from '@/i18n';

function ImportDialog({ open, onClose }) {
  const { connections, refreshProjects, projects } = useApp();
  const [connId, setConnId] = useState(null);
  const [repos, setRepos] = useState(null);
  const [search, setSearch] = useState('');
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(null);
  const conn = connections.find((c) => c.id === connId);
  const load = async (id = connId) => {
    if (!id) return;
    setLoading(true);
    setRepos(await attempt(() => api.listRemoteRepos(id, search || null), t('Could not list repositories')) || []);
    setLoading(false);
  };
  const imported = new Set(projects.filter((p) => p.connectionId === connId).map((p) => p.remoteId));
  const filtered = (repos || []).filter((r) => r.fullName.toLowerCase().includes(search.toLowerCase()));
  return (
    <Modal open={open} onClose={onClose} title={t('Import repositories')} description={t('Pick repositories from a connected account. Each becomes an independently configured project.')} size="lg">
      {connections.length === 0 ? (
        <EmptyState icon={FolderGit2} title={t('No connections')} description={t('Add a GitHub or GitLab connection first.')} action={<Link to="/settings?tab=connections"><Button size="sm" variant="primary">{t('Add connection')}</Button></Link>} />
      ) : (
        <div className="space-y-3">
          <div className="flex gap-2">
            <Select value={connId} onChange={(v) => { setConnId(v); setRepos(null); if (v) load(v); }} placeholder={t('Choose a connection…')} options={connections.map((c) => ({ value: c.id, label: `${c.name} (${c.platform} · ${c.baseUrl})` }))} />
            <div className="relative w-64">
              <Search className="absolute left-2.5 top-2 size-4 text-faint" />
              <Input value={search} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && load()} placeholder={t('Filter…')} className="pl-8" />
            </div>
            <Button icon={RefreshCw} onClick={() => load()} disabled={!connId} loading={loading}>
              {t('Load')}
            </Button>
          </div>
          <div className="max-h-[420px] overflow-y-auto rounded-md border border-line">
            {loading && <div className="grid place-items-center py-10"><Spinner /></div>}
            {!loading && repos && filtered.length === 0 && <div className="py-10 text-center text-xs text-faint">{t('No repositories found.')}</div>}
            {!loading &&
              filtered.map((r) => (
                <div key={r.remoteId} className="flex items-center gap-3 border-b border-line px-3 py-2 last:border-0">
                  {r.visibility === 'public' ? <Globe className="size-3.5 text-faint" /> : <Lock className="size-3.5 text-faint" />}
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] text-fg">{r.fullName}</div>
                    <div className="truncate text-[11px] text-faint">
                      {r.description || t('No description')} · {r.defaultBranch || '—'} · {t('active')} {timeAgo(r.lastActivityAt)}
                    </div>
                  </div>
                  {r.primaryLanguage && <Badge>{r.primaryLanguage}</Badge>}
                  {imported.has(r.remoteId) ? (
                    <Badge tone="ok">{t('Imported')}</Badge>
                  ) : (
                    <Button
                      size="sm"
                      icon={Download}
                      loading={importing === r.remoteId}
                      onClick={async () => {
                        setImporting(r.remoteId);
                        const p = await attempt(() => api.importProject(conn.id, r), t('Import failed'));
                        setImporting(null);
                        if (p) {
                          toast.success(t('Project imported'), p.name);
                          refreshProjects();
                        }
                      }}
                    >
                      {t('Import')}
                    </Button>
                  )}
                </div>
              ))}
          </div>
        </div>
      )}
    </Modal>
  );
}

export function ProjectsPage() {
  const { projects, refreshProjects } = useApp();
  const [params, setParams] = useSearchParams();
  const platform = params.get('platform') || 'all';
  const [q, setQ] = useState('');
  const [importOpen, setImportOpen] = useState(false);
  const list = useMemo(
    () => projects.filter((p) => (platform === 'all' || p.platform === platform) && `${p.namespace}/${p.name}`.toLowerCase().includes(q.toLowerCase())),
    [projects, platform, q],
  );
  const count = (pl) => projects.filter((p) => pl === 'all' || p.platform === pl).length;
  return (
    <div>
      <PageHeader
        icon={FolderGit2}
        title={t('Projects')}
        description={t('Every repository is an independent project with its own AI provider, prompt, rules and automation.')}
        actions={
          <>
            <Link to="/local"><Button>{t('Add local repository')}</Button></Link>
            <Button variant="primary" icon={Plus} onClick={() => setImportOpen(true)}>{t('Import repositories')}</Button>
          </>
        }
      />
      <div className="px-6 pt-3">
        <div className="flex items-center justify-between gap-4">
          <Tabs
            value={platform}
            onChange={(v) => setParams(v === 'all' ? {} : { platform: v })}
            tabs={[
              { value: 'all', label: t('All'), count: count('all') },
              { value: 'github', label: t('GitHub'), count: count('github') },
              { value: 'gitlab', label: t('GitLab'), count: count('gitlab') },
              { value: 'local', label: t('Local'), count: count('local') },
            ]}
            className="flex-1"
          />
          <div className="relative w-64">
            <Search className="absolute left-2.5 top-2 size-4 text-faint" />
            <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('Search projects…')} className="pl-8" />
          </div>
        </div>
      </div>
      <div className="p-6">
        {list.length === 0 ? (
          <Card>
            <EmptyState icon={FolderGit2} title={t('No projects')} description={t('Import repositories from GitHub or GitLab, or add a local Git repository.')} action={<Button variant="primary" icon={Plus} onClick={() => setImportOpen(true)}>{t('Import repositories')}</Button>} />
          </Card>
        ) : (
          <div className="grid grid-cols-2 gap-3 xl:grid-cols-3">
            {list.map((p) => (
              <Card key={p.id} className="group relative p-4 transition-colors hover:border-line-strong">
                <Link to={`/projects/${p.id}`} className="absolute inset-0" aria-label={p.name} />
                <div className="flex items-start gap-2">
                  <PlatformBadge platform={p.platform} />
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-semibold text-fg">{p.name}</div>
                    <div className="truncate text-[11px] text-faint">{p.namespace || p.localPath}</div>
                  </div>
                  <button
                    aria-label={t('Favorite')}
                    className="relative z-10 text-faint hover:text-warn"
                    onClick={async () => { await attempt(() => api.setFavorite(p.id, !p.favorite)); refreshProjects(); }}
                  >
                    <Star className={cn('size-4', p.favorite && 'fill-warn text-warn')} />
                  </button>
                </div>
                <p className="mt-2 line-clamp-2 min-h-8 text-xs text-dim">{p.description || t('No description')}</p>
                <div className="mt-3 flex flex-wrap items-center gap-1">
                  {p.languages.slice(0, 3).map((l) => <Badge key={l}>{l}</Badge>)}
                  <span className="ml-auto text-[11px] text-faint">{t('synced')} {timeAgo(p.lastSyncedAt)}</span>
                </div>
              </Card>
            ))}
          </div>
        )}
      </div>
      <ImportDialog open={importOpen} onClose={() => setImportOpen(false)} />
    </div>
  );
}
