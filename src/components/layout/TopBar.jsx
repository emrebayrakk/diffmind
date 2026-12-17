import { useEffect, useState } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { ChevronRight, Search, Pause, Play, Moon, Sun, Activity, Languages, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { api, onEvent, EVENTS } from '@/services/api';
import { useApp, attempt } from '@/stores/appStore';
import { Kbd, Tooltip } from '@/components/common/ui';
import { t, LANGUAGES } from '@/i18n';
import { cn } from '@/utils/format';
import { WindowControls } from './WindowControls';

/** Human-readable breadcrumb for the current route. */
function useCrumbs() {
  const { pathname, search } = useLocation();
  const projects = useApp((s) => s.projects);
  const parts = pathname.split('/').filter(Boolean);
  const crumbs = [{ label: 'DiffMind', to: '/' }];
  const platform = new URLSearchParams(search).get('platform');
  const map = { projects: t('Projects'), local: t('Local repositories'), reviews: t('Review history'), automation: t('Automation center'), ai: t('AI management'), prompts: t('Prompt management'), settings: t('Settings') };
  if (parts.length === 0) crumbs.push({ label: t('Dashboard') });
  else if (parts[0] === 'requests') {
    crumbs.push({ label: platform === 'gitlab' ? t('Merge requests') : t('Pull requests'), to: `/requests?platform=${platform || 'github'}` });
    if (parts[1]) {
      const p = projects.find((x) => x.id === parts[1]);
      crumbs.push({ label: p ? p.name : t('Project') });
      crumbs.push({ label: `#${parts[2]}` });
    }
  } else {
    crumbs.push({ label: map[parts[0]] || parts[0], to: parts.length > 1 ? `/${parts[0]}` : undefined });
    if (parts[0] === 'projects' && parts[1]) crumbs.push({ label: projects.find((x) => x.id === parts[1])?.name || t('Project') });
    if (parts[0] === 'reviews' && parts[1]) crumbs.push({ label: t('Review') });
  }
  return crumbs;
}

export function TopBar({ onOpenPalette, collapsed, onToggleSidebar }) {
  const crumbs = useCrumbs();
  const { settings, saveSettings, theme, setTheme } = useApp();
  const [counts, setCounts] = useState(null);
  const paused = settings?.automationPaused;

  useEffect(() => {
    const load = () => api.automationOverview().then((o) => setCounts(o.counts)).catch(() => {});
    load();
    const offs = [onEvent(EVENTS.jobUpdated, load), onEvent(EVENTS.automationStatus, load)];
    const timer = setInterval(load, 20000);
    return () => {
      offs.forEach((o) => o());
      clearInterval(timer);
    };
  }, []);

  const active = (counts?.running || 0) + (counts?.pending || 0);
  const toggleLang = () => {
    const i = LANGUAGES.findIndex((l) => l.value === (settings?.language || 'tr'));
    attempt(() => saveSettings({ language: LANGUAGES[(i + 1) % LANGUAGES.length].value }), t('Could not save settings'));
  };

  return (
    // The bar doubles as the window title bar: empty areas drag the window, double-click maximizes.
    <header data-tauri-drag-region className="glass sticky top-0 z-30 flex h-12 shrink-0 select-none items-center gap-3 border-b border-line/70 pl-3 pr-4">
      <Tooltip content={collapsed ? t('Expand sidebar') : t('Collapse sidebar')} side="bottom">
        <button onClick={onToggleSidebar} aria-label={t('Toggle sidebar')} className="grid size-8 place-items-center rounded-lg text-faint transition-colors hover:bg-panel-2 hover:text-fg">
          {collapsed ? <PanelLeftOpen className="size-4" /> : <PanelLeftClose className="size-4" />}
        </button>
      </Tooltip>

      <nav data-tauri-drag-region aria-label={t('Breadcrumb')} className="flex min-w-0 items-center gap-1 text-[13px]">
        {crumbs.map((c, i) => (
          <span key={i} className="flex min-w-0 items-center gap-1">
            {i > 0 && <ChevronRight className="size-3.5 shrink-0 text-faint/70" />}
            {c.to && i < crumbs.length - 1 ? (
              <Link to={c.to} className="truncate text-faint transition-colors hover:text-fg">
                {c.label}
              </Link>
            ) : (
              <span className={cn('truncate', i === crumbs.length - 1 ? 'font-medium text-fg' : 'text-faint')}>{c.label}</span>
            )}
          </span>
        ))}
      </nav>

      <button
        onClick={onOpenPalette}
        className="mx-auto hidden h-8 w-full max-w-md items-center gap-2 rounded-lg border border-line bg-panel/70 px-3 text-[13px] text-faint transition-colors hover:border-line-strong hover:text-dim md:flex"
      >
        <Search className="size-4" />
        <span className="flex-1 text-left">{t('Search pages and projects…')}</span>
        <Kbd>Ctrl K</Kbd>
      </button>

      <div data-tauri-drag-region className="ml-auto flex h-full items-center gap-1.5">
        <Link
          to="/automation?tab=queue"
          className="flex h-8 items-center gap-1.5 rounded-lg border border-line bg-panel/70 px-2.5 text-xs text-dim transition-colors hover:border-line-strong hover:text-fg"
          title={t('Job queue')}
        >
          <Activity className={cn('size-3.5', active > 0 ? 'text-accent-2' : 'text-faint')} />
          <span className="tabular-nums">{active}</span>
          {(counts?.awaitingApproval || 0) > 0 && <span className="rounded-md bg-warn/15 px-1.5 text-[10px] font-semibold tabular-nums text-warn">{counts.awaitingApproval}</span>}
        </Link>

        <button
          onClick={() => attempt(async () => { await api.setAutomationPaused(!paused); await saveSettings({ automationPaused: !paused }); })}
          className={cn(
            'flex h-8 items-center gap-2 rounded-lg border px-2.5 text-xs font-medium transition-colors',
            paused ? 'border-warn/30 bg-warn/10 text-warn hover:bg-warn/15' : 'border-ok/25 bg-ok/10 text-ok hover:bg-ok/15',
          )}
        >
          <span className={cn('size-1.5 rounded-full', paused ? 'bg-warn' : 'animate-pulse bg-ok')} />
          {paused ? t('Paused') : t('Running')}
          {paused ? <Play className="size-3.5" /> : <Pause className="size-3.5" />}
        </button>

        <span className="mx-1 h-5 w-px bg-line" />

        <Tooltip content={t('Language')} side="bottom">
          <button onClick={toggleLang} aria-label={t('Language')} className="flex h-8 items-center gap-1 rounded-lg px-2 text-xs font-semibold uppercase text-dim transition-colors hover:bg-panel-2 hover:text-fg">
            <Languages className="size-4" />
            {settings?.language || 'tr'}
          </button>
        </Tooltip>
        <Tooltip content={theme === 'light' ? t('Dark theme') : t('Light theme')} side="bottom">
          <button aria-label={t('Toggle theme')} onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')} className="grid size-8 place-items-center rounded-lg text-dim transition-colors hover:bg-panel-2 hover:text-fg">
            {theme === 'light' ? <Moon className="size-4" /> : <Sun className="size-4" />}
          </button>
        </Tooltip>
        <WindowControls />
      </div>
    </header>
  );
}
