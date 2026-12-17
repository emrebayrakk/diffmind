import { NavLink, useLocation } from 'react-router-dom';
import { LayoutDashboard, FolderGit2, GitPullRequest, GitMerge, History, Zap, Bot, ScrollText, Settings, Folder, Moon, Sun, Pause, Play, Command } from 'lucide-react';
import { useApp, attempt } from '@/stores/appStore';
import { api } from '@/services/api';
import { cn } from '@/utils/format';
import { Kbd, Tooltip } from '@/components/common/ui';
import { t } from '@/i18n';

const GROUPS = () => [
  { title: null, items: [{ to: '/', label: t('Dashboard'), icon: LayoutDashboard, end: true }] },
  {
    title: t('Repositories'),
    items: [
      { to: '/projects', label: t('All projects'), icon: FolderGit2, end: true },
      { to: '/local', label: t('Local repositories'), icon: Folder },
    ],
  },
  {
    title: t('Reviews'),
    items: [
      { to: '/requests?platform=github', label: t('Pull requests'), icon: GitPullRequest, match: 'github' },
      { to: '/requests?platform=gitlab', label: t('Merge requests'), icon: GitMerge, match: 'gitlab' },
      { to: '/reviews', label: t('Review history'), icon: History },
    ],
  },
  { title: t('Automation'), items: [{ to: '/automation', label: t('Automation center'), icon: Zap }] },
  {
    title: t('AI'),
    items: [
      { to: '/ai', label: t('AI management'), icon: Bot },
      { to: '/prompts', label: t('Prompt management'), icon: ScrollText },
    ],
  },
];

export function Sidebar({ onOpenPalette }) {
  const location = useLocation();
  const { settings, theme, setTheme, saveSettings } = useApp();
  const paused = settings?.automationPaused;
  const isActive = (item) => {
    if (item.match) return location.pathname.startsWith('/requests') && new URLSearchParams(location.search).get('platform') === item.match;
    return undefined;
  };
  return (
    <aside className="flex w-[232px] shrink-0 flex-col border-r border-line bg-elev">
      <div className="flex items-center gap-2.5 px-4 pb-3 pt-4">
        <img src="/logo.svg" alt="" className="size-7" />
        <div className="leading-tight">
          <div className="text-[14px] font-semibold tracking-tight text-fg">{t('DiffMind')}</div>
          <div className="text-[10px] text-faint">{t('Local AI code review')}</div>
        </div>
      </div>
      <button onClick={onOpenPalette} className="mx-3 mb-2 flex h-8 items-center gap-2 rounded-md border border-line bg-panel px-2.5 text-xs text-faint transition-colors hover:border-line-strong hover:text-dim">
        <Command className="size-3.5" />
        <span className="flex-1 text-left">{t('Go to…')}</span>
        <Kbd>{t('Ctrl K')}</Kbd>
      </button>
      <nav className="min-h-0 flex-1 space-y-4 overflow-y-auto px-2 py-2">
        {GROUPS().map((g, i) => (
          <div key={i}>
            {g.title && <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-faint">{g.title}</div>}
            {g.items.map((item) => {
              const forced = isActive(item);
              return (
                <NavLink
                  key={item.to}
                  to={item.to}
                  end={item.end}
                  className={({ isActive: a }) => {
                    const active = forced ?? (item.match ? false : a);
                    return cn('group flex h-8 items-center gap-2.5 rounded-md px-2 text-[13px] transition-colors', active ? 'bg-panel-2 text-fg' : 'text-dim hover:bg-panel hover:text-fg');
                  }}
                >
                  <item.icon className="size-4 opacity-80" />
                  {item.label}
                </NavLink>
              );
            })}
          </div>
        ))}
      </nav>
      <div className="space-y-1 border-t border-line p-2">
        <button
          onClick={() => attempt(async () => { await api.setAutomationPaused(!paused); await saveSettings({ automationPaused: !paused }); })}
          className={cn('flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-[13px] transition-colors hover:bg-panel', paused ? 'text-warn' : 'text-dim')}
        >
          {paused ? <Play className="size-4" /> : <Pause className="size-4" />}
          {paused ? t('Resume automation') : t('Pause automation')}
          <span className={cn('ml-auto size-2 rounded-full', paused ? 'bg-warn' : 'bg-ok animate-pulse')} />
        </button>
        <div className="flex items-center gap-1">
          <NavLink to="/settings" className={({ isActive }) => cn('flex h-8 flex-1 items-center gap-2.5 rounded-md px-2 text-[13px] transition-colors', isActive ? 'bg-panel-2 text-fg' : 'text-dim hover:bg-panel hover:text-fg')}>
            <Settings className="size-4" />
            {t('Settings')}
          </NavLink>
          <Tooltip content={theme === 'light' ? t('Dark theme') : t('Light theme')}>
            <button aria-label={t('Toggle theme')} onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')} className="grid size-8 place-items-center rounded-md text-dim hover:bg-panel hover:text-fg">
              {theme === 'light' ? <Moon className="size-4" /> : <Sun className="size-4" />}
            </button>
          </Tooltip>
        </div>
      </div>
    </aside>
  );
}
