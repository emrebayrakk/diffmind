import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { History, Trash2 } from 'lucide-react';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp, attempt, toast } from '@/stores/appStore';
import { Button, Card, EmptyState, PageHeader, Select, Skeleton } from '@/components/common/ui';
import { ConfirmDialog } from '@/components/common/Dialog';
import { StatusBadge, PlatformBadge } from '@/components/common/domain';
import { timeAgo, shortSha, labelize } from '@/utils/format';
import { t } from '@/i18n';

export function ReviewHistory() {
  const { projects } = useApp();
  const [projectId, setProjectId] = useState(null);
  const [status, setStatus] = useState(null);
  const [items, setItems] = useState(null);
  const [confirm, setConfirm] = useState(false);
  const load = () => api.listExecutions({ projectId, status, limit: 300 }).then(setItems).catch(() => setItems([]));
  useEffect(() => {
    load();
    return onEvent(EVENTS.reviewCompleted, load);
  }, [projectId, status]); // eslint-disable-line react-hooks/exhaustive-deps
  const running = (items || []).filter((e) => e.status === 'running');
  return (
    <div>
      <PageHeader
        icon={History}
        title={t('Review history')}
        description={t('All AI reviews stored locally on this computer.')}
        actions={<Button variant="danger" icon={Trash2} onClick={() => setConfirm(true)}>{t('Delete history')}</Button>}
      />
      <div className="flex gap-2 px-6 pt-4">
        <Select className="w-64" value={projectId} onChange={setProjectId} placeholder={t('All projects')} options={projects.map((p) => ({ value: p.id, label: `${p.namespace ? p.namespace + '/' : ''}${p.name}` }))} />
        <Select className="w-48" value={status} onChange={setStatus} placeholder={t('Any status')} options={['running', 'completed', 'partially_completed', 'failed', 'cancelled'].map((s) => ({ value: s, label: s.replace('_', ' ') }))} />
      </div>
      <div className="space-y-4 p-6">
        {running.length > 0 && (
          <Card>
            <div className="border-b border-line px-4 py-2 text-xs font-semibold text-fg">{t('Active reviews')}</div>
            {running.map((e) => <Row key={e.id} e={e} projects={projects} />)}
          </Card>
        )}
        <Card className="overflow-hidden">
          {items === null ? (
            <div className="space-y-2 p-4">{[0, 1, 2].map((i) => <Skeleton key={i} className="h-10" />)}</div>
          ) : items.length === 0 ? (
            <EmptyState icon={History} title={t('No reviews')} description={t('Completed reviews will appear here.')} />
          ) : (
            <table className="w-full text-[13px]">
              <thead className="border-b border-line text-left text-[11px] uppercase tracking-wider text-faint">
                <tr>
                  <th className="px-4 py-2 font-medium">{t('Request')}</th>
                  <th className="px-2 py-2 font-medium">{t('Project')}</th>
                  <th className="px-2 py-2 font-medium">{t('Models')}</th>
                  <th className="px-2 py-2 font-medium">{t('Head')}</th>
                  <th className="px-2 py-2 font-medium">{t('Findings')}</th>
                  <th className="px-2 py-2 font-medium">{t('Source')}</th>
                  <th className="px-2 py-2 font-medium">{t('When')}</th>
                  <th className="px-4 py-2 font-medium">{t('Status')}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {items.map((e) => {
                  const p = projects.find((x) => x.id === e.projectId);
                  return (
                    <tr key={e.id} className="hover:bg-panel-2">
                      <td className="max-w-[320px] truncate px-4 py-2">
                        <Link to={`/reviews/${e.id}`} className="text-fg hover:underline">{e.requestNumber ? `#${e.requestNumber} ` : ''}{e.requestTitle || t('Review')}</Link>
                      </td>
                      <td className="px-2 py-2"><span className="flex items-center gap-1.5">{p && <PlatformBadge platform={p.platform} />}<span className="truncate text-dim">{e.projectName}</span></span></td>
                      <td className="max-w-[220px] truncate px-2 py-2 text-dim">{e.models.join(', ')}</td>
                      <td className="px-2 py-2 font-mono text-xs text-faint">{shortSha(e.headSha)}</td>
                      <td className="px-2 py-2 tabular-nums text-fg">{e.findingCount}</td>
                      <td className="px-2 py-2 text-dim">{labelize(e.source)}</td>
                      <td className="px-2 py-2 text-faint">{timeAgo(e.startedAt)}</td>
                      <td className="px-4 py-2"><StatusBadge status={e.status} /></td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </Card>
      </div>
      <ConfirmDialog
        open={confirm}
        onClose={() => setConfirm(false)}
        danger
        title={t('Delete review history?')}
        description={projectId ? t('Deletes all local reviews, findings and finished jobs for the selected project.') : t('Deletes all local reviews, findings and finished jobs for every project. Configuration is kept.')}
        confirmLabel={t('Delete')}
        onConfirm={async () => {
          await attempt(() => api.clearHistory(projectId));
          toast.success(t('History deleted'));
          load();
        }}
      />
    </div>
  );
}

function Row({ e }) {
  return (
    <Link to={`/reviews/${e.id}`} className="flex items-center gap-3 px-4 py-2 text-[13px] hover:bg-panel-2">
      <span className="flex-1 truncate text-fg">{e.requestNumber ? `#${e.requestNumber} ` : ''}{e.requestTitle}</span>
      <span className="text-xs text-faint">{e.models.join(', ')}</span>
      <StatusBadge status={e.status} />
    </Link>
  );
}
