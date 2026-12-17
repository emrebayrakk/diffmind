import { NavLink, useLocation } from 'react-router-dom';
import { LayoutDashboard, FolderGit2, GitPullRequest, GitMerge, History, Zap, Bot, ScrollText, Settings, Folder, Server } from 'lucide-react';
import { useApp } from '@/stores/appStore';
import { cn } from '@/utils/format';
import { Tooltip } from '@/components/common/ui';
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

function NavItem({ item, collapsed, forced }) {
  const link = (
    <NavLink
      to={item.to}
      end={item.end}
      aria-label={collapsed ? item.label : undefined}
      className={({ isActive: a }) => {
        const active = forced ?? (item.match ? false : a);
        return cn(
          'group relative flex h-9 items-center gap-3 rounded-lg text-[13px] transition-colors',
          collapsed ? 'justify-center px-0' : 'px-2.5',
          active ? 'nav-active bg-panel-2 font-medium text-fg ring-1 ring-line' : 'text-dim hover:bg-panel-2/60 hover:text-fg',
        );
      }}
    >
      <item.icon className="size-[18px] shrink-0 opacity-90" />
      {!collapsed && <span className="truncate">{item.label}</span>}
    </NavLink>
  );
  return collapsed ? (
    <Tooltip content={item.label} side="right">
      <span className="block w-full">{link}</span>
    </Tooltip>
  ) : (
    link
  );
}

export function Sidebar({ collapsed }) {
  const location = useLocation();
  const connections = useApp((s) => s.connections);
  const isActive = (item) => {
    if (item.match) return location.pathname.startsWith('/requests') && new URLSearchParams(location.search).get('platform') === item.match;
    return undefined;
  };
  const connected = connections.filter((c) => c.status === 'connected');
  return (
    <aside className={cn('flex shrink-0 flex-col border-r border-line/70 bg-elev/80 transition-[width] duration-200', collapsed ? 'w-[64px]' : 'w-[240px]')}>
      <div data-tauri-drag-region className={cn('flex h-12 shrink-0 select-none items-center gap-2.5 border-b border-line/70', collapsed ? 'justify-center' : 'px-4')}>
        <img src="/logo.svg" alt="" draggable="false" className="pointer-events-none size-7 drop-shadow-[0_4px_12px_rgba(75,140,255,0.35)]" />
        {!collapsed && (
          <div className="leading-tight">
            <div className="text-[15px] font-semibold tracking-tight text-fg">DiffMind</div>
            <div className="text-[10.5px] text-faint">{t('Local AI code review')}</div>
          </div>
        )}
      </div>
      <nav className={cn('min-h-0 flex-1 space-y-5 overflow-y-auto py-4', collapsed ? 'px-2.5' : 'px-3')}>
        {GROUPS().map((g, i) => (
          <div key={i} className="space-y-0.5">
            {g.title && !collapsed && <div className="px-2.5 pb-1.5 text-[10px] font-semibold uppercase tracking-[0.12em] text-faint/80">{g.title}</div>}
            {g.title && collapsed && <div className="mx-auto mb-2 h-px w-6 bg-line" />}
            {g.items.map((item) => (
              <NavItem key={item.to} item={item} collapsed={collapsed} forced={isActive(item)} />
            ))}
          </div>
        ))}
      </nav>
      <div className={cn('space-y-2 border-t border-line/70', collapsed ? 'p-2.5' : 'p-3')}>
        {!collapsed && (
          <NavLink to="/settings?tab=connections" className="surface flex items-center gap-2.5 px-3 py-2.5 transition-colors hover:border-line-strong">
            <span className={cn('grid size-7 place-items-center rounded-md', connected.length ? 'bg-ok/12 text-ok' : 'bg-panel-2 text-faint')}>
              <Server className="size-3.5" />
            </span>
            <span className="min-w-0 flex-1 leading-tight">
              <span className="block truncate text-[12px] font-medium text-fg">
                {connected.length ? connected.map((c) => (c.username ? `@${c.username}` : c.name)).join(', ') : t('No connections')}
              </span>
              <span className="block truncate text-[10.5px] text-faint">{connected.length ? t('{n} connected', { n: connected.length }) : t('Add GitHub or GitLab')}</span>
            </span>
          </NavLink>
        )}
        <NavItem item={{ to: '/settings', label: t('Settings'), icon: Settings }} collapsed={collapsed} />
      </div>
    </aside>
  );
}
