import { forwardRef, useState } from 'react';
import { Loader2, X, Info } from 'lucide-react';
import { motion } from 'framer-motion';
import { cn } from '@/utils/format';
import { t } from '@/i18n';

const VARIANTS = {
  primary: 'accent-grad text-[#04131f] font-semibold shadow-[0_6px_20px_-8px_color-mix(in_srgb,var(--accent-2)_70%,transparent)] hover:brightness-110 hover:shadow-[0_8px_24px_-8px_color-mix(in_srgb,var(--accent-2)_80%,transparent)]',
  secondary: 'bg-panel-2/80 text-fg border border-line hover:border-line-strong hover:bg-panel-2',
  ghost: 'text-dim hover:text-fg hover:bg-panel-2',
  danger: 'bg-danger/15 text-danger border border-danger/30 hover:bg-danger/25',
  outline: 'border border-line text-fg hover:bg-panel-2',
};
const SIZES = { xs: 'h-6 px-2 text-[11px] gap-1', sm: 'h-7 px-2.5 text-xs gap-1.5', md: 'h-9 px-3.5 text-[13px] gap-2', lg: 'h-10 px-4 text-sm gap-2' };

export const Button = forwardRef(function Button({ variant = 'secondary', size = 'md', loading, icon: Icon, className, children, disabled, ...props }, ref) {
  return (
    <button
      ref={ref}
      disabled={disabled || loading}
      className={cn('inline-flex shrink-0 select-none items-center justify-center rounded-lg font-medium transition-all active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-50 disabled:active:scale-100', VARIANTS[variant], SIZES[size], className)}
      {...props}
    >
      {loading ? <Loader2 className="size-3.5 animate-spin" /> : Icon ? <Icon className="size-3.5" /> : null}
      {children}
    </button>
  );
});

export function IconButton({ icon: Icon, label, className, size = 'md', ...props }) {
  return (
    <Tooltip content={label}>
      <button aria-label={label} className={cn('inline-flex items-center justify-center rounded-lg text-dim transition-colors hover:bg-panel-2 hover:text-fg disabled:opacity-40', size === 'sm' ? 'size-7' : 'size-9', className)} {...props}>
        <Icon className={size === 'sm' ? 'size-3.5' : 'size-4'} />
      </button>
    </Tooltip>
  );
}

export const Input = forwardRef(function Input({ className, ...props }, ref) {
  return <input ref={ref} className={cn('h-9 w-full rounded-lg border border-line bg-elev px-2.5 text-[13px] text-fg placeholder:text-faint outline-none transition-colors focus:border-accent-2 focus:ring-4 focus:ring-accent-2/10 transition-shadow', className)} {...props} />;
});

export const Textarea = forwardRef(function Textarea({ className, ...props }, ref) {
  return <textarea ref={ref} className={cn('w-full rounded-lg border border-line bg-elev px-2.5 py-2 text-[13px] text-fg placeholder:text-faint outline-none focus:border-accent-2 focus:ring-4 focus:ring-accent-2/10 transition-shadow', className)} {...props} />;
});

export function Select({ value, onChange, options, className, placeholder, ...props }) {
  return (
    <select
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
      className={cn('h-9 w-full rounded-lg border border-line bg-elev px-2 text-[13px] text-fg outline-none focus:border-accent-2 focus:ring-4 focus:ring-accent-2/10 transition-shadow', className)}
      {...props}
    >
      {placeholder !== undefined && <option value="">{placeholder}</option>}
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

export function Switch({ checked, onChange, disabled, label, description }) {
  const btn = (
    <button
      type="button"
      role="switch"
      aria-checked={!!checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn('relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full border transition-colors disabled:opacity-40', checked ? 'border-accent bg-accent/80' : 'border-line-strong bg-panel-2')}
    >
      <motion.span layout transition={{ type: 'spring', stiffness: 600, damping: 35 }} className={cn('absolute size-3 rounded-full', checked ? 'left-[15px] bg-accent-ink' : 'left-[2px] bg-dim')} />
    </button>
  );
  if (!label) return btn;
  return (
    <label className="flex cursor-pointer items-start justify-between gap-4 py-1.5">
      <span className="min-w-0">
        <span className="block text-[13px] text-fg">{label}</span>
        {description && <span className="mt-0.5 block text-xs text-faint">{description}</span>}
      </span>
      {btn}
    </label>
  );
}

export function Checkbox({ checked, onChange, label, className }) {
  return (
    <label className={cn('inline-flex cursor-pointer items-center gap-2 text-[13px]', className)}>
      <input type="checkbox" checked={!!checked} onChange={(e) => onChange(e.target.checked)} className="size-3.5 accent-[var(--accent)]" />
      {label}
    </label>
  );
}

const BADGE = {
  neutral: 'bg-panel-2 text-dim border-line',
  accent: 'bg-accent/12 text-accent border-accent/25',
  blue: 'bg-accent-2/12 text-accent-2 border-accent-2/25',
  danger: 'bg-danger/12 text-danger border-danger/25',
  warn: 'bg-warn/12 text-warn border-warn/25',
  ok: 'bg-ok/12 text-ok border-ok/25',
};

export function Badge({ tone = 'neutral', className, children, icon: Icon }) {
  return (
    <span className={cn('inline-flex h-5 items-center gap-1 whitespace-nowrap rounded border px-1.5 text-[11px] font-medium', BADGE[tone], className)}>
      {Icon && <Icon className="size-3" />}
      {children}
    </span>
  );
}

export function Card({ className, children, ...props }) {
  return (
    <div className={cn('surface', className)} {...props}>
      {children}
    </div>
  );
}

export function CardHeader({ title, description, actions, className }) {
  return (
    <div className={cn('flex items-start justify-between gap-3 border-b border-line/70 px-4 py-3.5', className)}>
      <div className="min-w-0">
        <h3 className="text-[13px] font-semibold tracking-tight text-fg">{title}</h3>
        {description && <p className="mt-0.5 text-xs text-faint">{description}</p>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}

export function Field({ label, hint, children, className }) {
  return (
    <label className={cn('block', className)}>
      <span className="mb-1 block text-xs font-medium text-dim">{label}</span>
      {children}
      {hint && <span className="mt-1 block text-[11px] text-faint">{hint}</span>}
    </label>
  );
}

export function Skeleton({ className }) {
  return <div className={cn('skeleton rounded', className)} />;
}

export function EmptyState({ icon: Icon = Info, title, description, action }) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-16 text-center">
      <div className="mb-3 grid size-11 place-items-center rounded-xl border border-line bg-panel-2 text-dim">
        <Icon className="size-5" />
      </div>
      <h3 className="text-sm font-semibold text-fg">{title}</h3>
      {description && <p className="mt-1 max-w-sm text-xs leading-relaxed text-faint">{description}</p>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function Tabs({ tabs, value, onChange, className }) {
  return (
    <div role="tablist" className={cn('flex items-center gap-1 border-b border-line/70', className)}>
      {tabs.map((tab) => (
        <button key={tab.value} role="tab" aria-selected={value === tab.value} onClick={() => onChange(tab.value)} className={cn('relative rounded-t-md px-3 py-2.5 text-[13px] font-medium transition-colors', value === tab.value ? 'text-fg' : 'text-faint hover:text-dim')}>
          <span className="flex items-center gap-1.5">
            {tab.icon && <tab.icon className="size-3.5" />}
            {tab.label}
            {tab.count !== undefined && <span className="rounded bg-panel-2 px-1 text-[10px] text-dim">{tab.count}</span>}
          </span>
          {value === tab.value && <motion.span layoutId={`tab-${tabs.map((x) => x.value).join()}`} className="accent-grad absolute inset-x-2 -bottom-px h-0.5 rounded" />}
        </button>
      ))}
    </div>
  );
}

export function Segmented({ options, value, onChange }) {
  return (
    <div className="inline-flex rounded-lg border border-line bg-elev p-0.5">
      {options.map((o) => (
        <button key={o.value} onClick={() => onChange(o.value)} className={cn('flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium transition-colors', value === o.value ? 'bg-panel-2 text-fg shadow-sm ring-1 ring-line' : 'text-faint hover:text-dim')}>
          {o.icon && <o.icon className="size-3.5" />}
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Tooltip({ content, children, side = 'top' }) {
  const [open, setOpen] = useState(false);
  if (!content) return children;
  return (
    <span className="relative inline-flex" onMouseEnter={() => setOpen(true)} onMouseLeave={() => setOpen(false)} onFocus={() => setOpen(true)} onBlur={() => setOpen(false)}>
      {children}
      {open && (
        <span role="tooltip" className={cn('pointer-events-none absolute z-50 whitespace-nowrap rounded-md border border-line bg-panel-2 px-2 py-1 text-[11px] text-fg shadow-pop', side === 'top' && 'bottom-full left-1/2 mb-1.5 -translate-x-1/2', side === 'bottom' && 'left-1/2 top-full mt-1.5 -translate-x-1/2', side === 'right' && 'left-full top-1/2 ml-2 -translate-y-1/2')}>
          {content}
        </span>
      )}
    </span>
  );
}

export function Kbd({ children }) {
  return <kbd className="rounded border border-line bg-panel-2 px-1 font-mono text-[10px] text-dim">{children}</kbd>;
}

export function PageHeader({ title, description, actions, icon: Icon, eyebrow }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-4 px-6 pb-5 pt-6">
      <div className="flex min-w-0 items-center gap-3.5">
        {Icon && (
          <div className="relative grid size-11 shrink-0 place-items-center rounded-xl border border-line bg-panel-2 text-accent shadow-[0_8px_24px_-12px_color-mix(in_srgb,var(--accent-2)_60%,transparent)]">
            <Icon className="size-5" />
            <span className="accent-grad absolute inset-x-2 -bottom-px h-px opacity-80" />
          </div>
        )}
        <div className="min-w-0">
          {eyebrow && <div className="mb-0.5 text-[10px] font-semibold uppercase tracking-[0.14em] text-faint">{eyebrow}</div>}
          <h1 className="truncate text-[22px] font-semibold tracking-tight text-fg">{title}</h1>
          {description && <p className="mt-1 max-w-3xl text-[13px] leading-relaxed text-faint">{description}</p>}
        </div>
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}

export function Spinner({ className }) {
  return <Loader2 className={cn('size-4 animate-spin text-dim', className)} />;
}

/** Comma/enter separated tag editor for string lists. */
export function TagInput({ value = [], onChange, placeholder }) {
  const [draft, setDraft] = useState('');
  const add = () => {
    const parts = draft.split(',').map((s) => s.trim()).filter(Boolean);
    if (parts.length) onChange([...new Set([...value, ...parts])]);
    setDraft('');
  };
  return (
    <div className="flex min-h-8 w-full flex-wrap items-center gap-1 rounded-md border border-line bg-elev px-1.5 py-1 focus-within:border-accent-2">
      {value.map((tag) => (
        <span key={tag} className="inline-flex items-center gap-1 rounded bg-panel-2 px-1.5 py-0.5 font-mono text-[11px] text-fg">
          {tag}
          <button type="button" aria-label={`Remove ${tag}`} onClick={() => onChange(value.filter((x) => x !== tag))} className="text-faint hover:text-danger">
            <X className="size-3" />
          </button>
        </span>
      ))}
      <input
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ',') {
            e.preventDefault();
            add();
          } else if (e.key === 'Backspace' && !draft && value.length) onChange(value.slice(0, -1));
        }}
        onBlur={add}
        placeholder={value.length ? '' : placeholder}
        className="min-w-24 flex-1 bg-transparent px-1 text-[12px] text-fg outline-none placeholder:text-faint"
      />
    </div>
  );
}

export function Stat({ label, value, icon: Icon, tone = 'neutral', sub }) {
  const tones = { neutral: 'text-fg', accent: 'text-accent', danger: 'text-danger', warn: 'text-warn', blue: 'text-accent-2', ok: 'text-ok' };
  const chips = { neutral: 'bg-panel-2 text-dim', accent: 'bg-accent/12 text-accent', danger: 'bg-danger/12 text-danger', warn: 'bg-warn/12 text-warn', blue: 'bg-accent-2/12 text-accent-2', ok: 'bg-ok/12 text-ok' };
  return (
    <Card className="surface-hover relative overflow-hidden px-4 py-4">
      <div className="flex items-center justify-between">
        <span className="text-[12px] font-medium text-faint">{label}</span>
        {Icon && (
          <span className={cn('grid size-8 place-items-center rounded-lg', chips[tone])}>
            <Icon className="size-4" />
          </span>
        )}
      </div>
      <div className={cn('mt-2 text-[28px] font-semibold leading-none tabular-nums tracking-tight', tones[tone])}>{value}</div>
      {sub && <div className="mt-1.5 text-[11px] text-faint">{sub}</div>}
    </Card>
  );
}
