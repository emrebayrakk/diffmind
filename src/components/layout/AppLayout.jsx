import { useEffect, useState } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { motion } from 'framer-motion';
import { Sidebar } from './Sidebar';
import { TopBar } from './TopBar';
import { CommandPalette } from './CommandPalette';
import { Toaster } from '@/components/common/Toaster';
import { useApp, toast } from '@/stores/appStore';
import { api, onEvent, EVENTS } from '@/services/api';
import { t } from '@/i18n';

let recoveryChecked = false;

const SHORTCUTS = { 1: '/', 2: '/projects', 3: '/requests?platform=github', 4: '/reviews', 5: '/automation', 6: '/ai', 7: '/prompts', 8: '/settings' };

export function AppLayout() {
  const [palette, setPalette] = useState(false);
  useEffect(() => {
    if (recoveryChecked) return;
    recoveryChecked = true;
    api.appInfo().then((info) => {
      if (info?.dbRecoveredFrom) toast.error(t('The local database was damaged and has been recovered'), t('Readable data was kept. A backup of the damaged file is at {path}', { path: info.dbRecoveredFrom }));
    }).catch(() => {});
  }, []);
  const [collapsed, setCollapsed] = useState(() => localStorage.getItem('diffmind-sidebar') === 'collapsed');
  const toggleSidebar = () =>
    setCollapsed((c) => {
      localStorage.setItem('diffmind-sidebar', c ? 'expanded' : 'collapsed');
      return !c;
    });
  const location = useLocation();
  const navigate = useNavigate();
  const refreshSettings = useApp((s) => s.refreshSettings);

  useEffect(() => {
    const onKey = (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPalette((p) => !p);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        toggleSidebar();
      } else if ((e.ctrlKey || e.metaKey) && SHORTCUTS[e.key]) {
        e.preventDefault();
        navigate(SHORTCUTS[e.key]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [navigate]);

  useEffect(() => {
    const offs = [
      onEvent(EVENTS.automationStatus, () => refreshSettings()),
      onEvent(EVENTS.reviewCompleted, (p) => {
        if (p?.status === 'failed' && p?.runId) toast.error(t('Review failed'), p.error?.message || p.error);
      }),
    ];
    return () => offs.forEach((o) => o());
  }, [refreshSettings]);

  return (
    <div className="flex h-full">
      <Sidebar collapsed={collapsed} />
      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <TopBar onOpenPalette={() => setPalette(true)} collapsed={collapsed} onToggleSidebar={toggleSidebar} />
        <motion.div key={location.pathname} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.2, ease: 'easeOut' }} className="min-h-0 flex-1 overflow-y-auto">
          <Outlet />
        </motion.div>
      </main>
      <CommandPalette open={palette} onClose={() => setPalette(false)} />
      <Toaster />
    </div>
  );
}
