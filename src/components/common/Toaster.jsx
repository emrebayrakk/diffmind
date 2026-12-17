import { AnimatePresence, motion } from 'framer-motion';
import { CircleCheck, CircleX, Info, X } from 'lucide-react';
import { useToasts } from '@/stores/appStore';
import { t } from '@/i18n';

const ICONS = { success: CircleCheck, error: CircleX, info: Info };
const TONES = { success: 'text-ok', error: 'text-danger', info: 'text-accent-2' };

export function Toaster() {
  const { toasts, dismiss } = useToasts();
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-[60] flex w-[360px] flex-col gap-2" aria-live="polite">
      <AnimatePresence>
        {toasts.map((item) => {
          const Icon = ICONS[item.kind] || Info;
          return (
            <motion.div
              key={item.id}
              layout
              initial={{ opacity: 0, x: 24 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: 24 }}
              className="pointer-events-auto flex gap-3 rounded-lg border border-line bg-panel px-3.5 py-3 shadow-pop"
            >
              <Icon className={`mt-0.5 size-4 shrink-0 ${TONES[item.kind]}`} />
              <div className="min-w-0 flex-1">
                <div className="text-[13px] font-medium text-fg">{item.title}</div>
                {item.description && <div className="mt-0.5 break-words text-xs text-dim">{item.description}</div>}
              </div>
              <button onClick={() => dismiss(item.id)} aria-label={t('Dismiss')} className="h-fit text-faint hover:text-fg">
                <X className="size-3.5" />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
