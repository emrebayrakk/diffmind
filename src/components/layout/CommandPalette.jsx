import { useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { AnimatePresence, motion } from 'framer-motion';
import { Search, CornerDownLeft } from 'lucide-react';
import { useApp } from '@/stores/appStore';
import { cn } from '@/utils/format';
import { t } from '@/i18n';

const PAGES = () => [
  [t('Dashboard'), '/'],
  [t('All projects'), '/projects'],
  [t('Local repositories'), '/local'],
  [t('Pull requests (GitHub)'), '/requests?platform=github'],
  [t('Merge requests (GitLab)'), '/requests?platform=gitlab'],
  [t('Review history'), '/reviews'],
  [t('Automation center'), '/automation'],
  [t('AI management'), '/ai'],
  [t('Review profiles'), '/ai?tab=profiles'],
  [t('Prompt management'), '/prompts'],
  [t('Settings · Connections'), '/settings?tab=connections'],
  [t('Settings · Privacy'), '/settings?tab=privacy'],
  [t('Settings · Storage'), '/settings?tab=storage'],
  [t('Settings · Logs'), '/settings?tab=logs'],
];

export function CommandPalette({ open, onClose }) {
  const navigate = useNavigate();
  const projects = useApp((s) => s.projects);
  const [q, setQ] = useState('');
  const [idx, setIdx] = useState(0);
  const items = useMemo(() => {
    const all = [...PAGES().map(([label, to]) => ({ label, to, group: t('Pages') })), ...projects.map((p) => ({ label: `${p.namespace ? p.namespace + '/' : ''}${p.name}`, to: `/projects/${p.id}`, group: t('Projects') }))];
    const s = q.trim().toLowerCase();
    return s ? all.filter((i) => i.label.toLowerCase().includes(s)) : all;
  }, [q, projects]);
  useEffect(() => {
    setIdx(0);
  }, [q, open]);
  useEffect(() => {
    if (!open) setQ('');
  }, [open]);
  const go = (item) => {
    if (!item) return;
    navigate(item.to);
    onClose();
  };
  return (
    <AnimatePresence>
      {open && (
        <motion.div className="fixed inset-0 z-50 flex justify-center pt-[12vh]" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
          <div className="absolute inset-0 bg-black/50" onClick={onClose} />
          <motion.div initial={{ y: -8, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: -8, opacity: 0 }} className="relative h-fit w-[560px] overflow-hidden rounded-xl border border-line bg-panel shadow-pop">
            <div className="flex items-center gap-2 border-b border-line px-3">
              <Search className="size-4 text-faint" />
              <input
                autoFocus
                value={q}
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown') { e.preventDefault(); setIdx((i) => Math.min(i + 1, items.length - 1)); }
                  if (e.key === 'ArrowUp') { e.preventDefault(); setIdx((i) => Math.max(i - 1, 0)); }
                  if (e.key === 'Enter') go(items[idx]);
                  if (e.key === 'Escape') onClose();
                }}
                placeholder={t('Search pages and projects…')}
                className="h-11 flex-1 bg-transparent text-sm text-fg outline-none placeholder:text-faint"
              />
            </div>
            <div className="max-h-[360px] overflow-y-auto p-1.5">
              {items.length === 0 && <div className="px-3 py-6 text-center text-xs text-faint">{t('No matches')}</div>}
              {items.map((item, i) => (
                <button key={item.to + item.label} onMouseEnter={() => setIdx(i)} onClick={() => go(item)} className={cn('flex h-8 w-full items-center gap-2 rounded-md px-2.5 text-left text-[13px]', i === idx ? 'bg-panel-2 text-fg' : 'text-dim')}>
                  <span className="w-16 text-[10px] uppercase tracking-wider text-faint">{item.group}</span>
                  <span className="flex-1 truncate">{item.label}</span>
                  {i === idx && <CornerDownLeft className="size-3.5 text-faint" />}
                </button>
              ))}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
