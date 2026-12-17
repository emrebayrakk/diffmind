import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { t } from '@/i18n';
import { cn } from '@/utils/format';

/** Custom minimize / maximize / close buttons for the frameless window (Windows-style). */
export function WindowControls() {
  const [maximized, setMaximized] = useState(false);
  const win = (() => {
    try {
      return getCurrentWindow();
    } catch {
      return null;
    }
  })();

  useEffect(() => {
    if (!win) return undefined;
    let off;
    const sync = () => win.isMaximized().then(setMaximized).catch(() => {});
    sync();
    win.onResized(sync).then((u) => (off = u)).catch(() => {});
    return () => off && off();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  if (!win) return null;
  const btn = 'grid h-full w-12 place-items-center text-dim transition-colors';
  return (
    <div className="-mr-4 ml-1 flex h-full items-stretch">
      <button aria-label={t('Minimize')} title={t('Minimize')} onClick={() => win.minimize()} className={cn(btn, 'hover:bg-panel-2 hover:text-fg')}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
        </svg>
      </button>
      <button aria-label={maximized ? t('Restore') : t('Maximize')} title={maximized ? t('Restore') : t('Maximize')} onClick={() => win.toggleMaximize()} className={cn(btn, 'hover:bg-panel-2 hover:text-fg')}>
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1">
            <rect x="0.5" y="2.5" width="7" height="7" />
            <path d="M2.5 2.5V0.5h7v7h-2" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1">
            <rect x="0.5" y="0.5" width="9" height="9" />
          </svg>
        )}
      </button>
      <button aria-label={t('Close')} title={t('Close')} onClick={() => win.close()} className={cn(btn, 'hover:bg-[#e81123] hover:text-white')}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1" />
        </svg>
      </button>
    </div>
  );
}
