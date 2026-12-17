import { useEffect, useState } from 'react';
import { Check, X, EyeOff, Pencil, CircleCheck, MapPin, MapPinOff, ShieldCheck, ShieldQuestion, Users, Repeat } from 'lucide-react';
import { SeverityBadge, SEVERITY_DOT } from '@/components/common/domain';
import { Badge, Button, Textarea, Tooltip, Checkbox } from '@/components/common/ui';
import { cn, labelize, sevLabel, SEVERITIES } from '@/utils/format';
import { t } from '@/i18n';

const STATUS_TONE = { open: 'neutral', approved: 'accent', ignored: 'neutral', rejected: 'danger', reviewed: 'blue', published: 'ok', publish_failed: 'danger' };

export function FindingListItem({ f, selected, onClick, checked, onCheck, selectable }) {
  return (
    <div onClick={onClick} className={cn('group flex cursor-pointer gap-2.5 border-b border-line px-3 py-2.5 transition-colors', selected ? 'bg-panel-2' : 'hover:bg-panel-2/60', ['rejected', 'ignored'].includes(f.status) && 'opacity-50')}>
      {selectable && (
        <span onClick={(e) => e.stopPropagation()} className="pt-0.5">
          <Checkbox checked={checked} onChange={onCheck} />
        </span>
      )}
      <span className={cn('mt-1.5 size-2 shrink-0 rounded-full', SEVERITY_DOT[f.severity])} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[13px] font-medium text-fg">{f.title}</div>
        <div className="mt-0.5 flex items-center gap-1.5 text-[11px] text-faint">
          <span className="truncate font-mono">
            {f.filePath}
            {f.endLine ? `:${f.endLine}` : ''}
          </span>
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-1">
          <SeverityBadge severity={f.severity} />
          <Badge>{labelize(f.category)}</Badge>
          <Badge tone={STATUS_TONE[f.status]}>{labelize(f.status)}</Badge>
          {!f.mapping && <Badge tone="warn" icon={MapPinOff}>{t('general')}</Badge>}
          {f.sources?.length > 1 && <Badge tone="blue" icon={Users}>{t('{n} models', { n: f.sources.length })}</Badge>}
          {f.carriedOver && <Badge icon={Repeat}>{t('seen before')}</Badge>}
        </div>
      </div>
      <span className="shrink-0 text-[11px] tabular-nums text-faint">{Math.round(f.confidence * 100)}%</span>
    </div>
  );
}

export function FindingDetail({ f, onUpdate, readOnly }) {
  const [editing, setEditing] = useState(false);
  const [body, setBody] = useState('');
  useEffect(() => {
    setEditing(false);
    setBody(f?.commentBody || defaultBody(f));
  }, [f?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!f) return <div className="px-4 py-10 text-center text-xs text-faint">{t('Select a finding to see details.')}</div>;
  const decided = f.status === 'published';
  const set = (patch) => onUpdate(f.id, patch);
  return (
    <div className="space-y-4 px-4 py-4">
      <div>
        <div className="flex flex-wrap items-center gap-1.5">
          <SeverityBadge severity={f.severity} />
          <Badge>{labelize(f.category)}</Badge>
          <Badge tone={STATUS_TONE[f.status]}>{labelize(f.status)}</Badge>
        </div>
        <h3 className="mt-2 text-sm font-semibold leading-snug text-fg">{f.title}</h3>
        <div className="mt-1 font-mono text-[11px] text-faint">
          {f.filePath}
          {f.startLine && f.endLine && f.startLine !== f.endLine ? `:${f.startLine}-${f.endLine}` : f.endLine ? `:${f.endLine}` : ''} · {f.side === 'old' ? t('old side') : t('new side')}
        </div>
      </div>

      <div className="grid grid-cols-2 gap-2 text-[11px]">
        <div className="rounded-md border border-line bg-elev px-2.5 py-2">
          <div className="text-faint">{t('Confidence')}</div>
          <div className="mt-0.5 flex items-center gap-2">
            <div className="h-1.5 flex-1 overflow-hidden rounded bg-panel-2">
              <div className="h-full rounded bg-accent" style={{ width: `${Math.round(f.confidence * 100)}%` }} />
            </div>
            <span className="tabular-nums text-fg">{Math.round(f.confidence * 100)}%</span>
          </div>
        </div>
        <div className="rounded-md border border-line bg-elev px-2.5 py-2">
          <div className="text-faint">{t('Diff position')}</div>
          <div className="mt-0.5 flex items-center gap-1 text-fg">
            {f.mapping ? (
              <>
                <MapPin className="size-3 text-ok" /> {t('inline · line {n}', { n: f.mapping.line })}
              </>
            ) : (
              <Tooltip content={f.unmappedReason || t('not mappable')}>
                <span className="flex items-center gap-1 text-warn">
                  <MapPinOff className="size-3" /> general comment
                </span>
              </Tooltip>
            )}
          </div>
        </div>
        <div className="col-span-2 flex items-center gap-1.5 rounded-md border border-line bg-elev px-2.5 py-2">
          {f.evidenceVerified ? <ShieldCheck className="size-3.5 text-ok" /> : <ShieldQuestion className="size-3.5 text-warn" />}
          <span className="text-dim">{f.evidenceVerified ? t('Evidence verified in the diff') : t('Evidence could not be verified in the diff — check carefully')}</span>
        </div>
      </div>

      <Section title={t('Description')}>{f.description}</Section>
      {f.evidence && (
        <div>
          <SectionTitle>{t('Evidence')}</SectionTitle>
          <pre className="overflow-x-auto rounded-md border border-line bg-elev p-2.5 font-mono text-[11px] leading-relaxed text-fg">{f.evidence}</pre>
        </div>
      )}
      {f.impact && <Section title={t('Impact')}>{f.impact}</Section>}
      {f.recommendation && <Section title={t('Recommendation')}>{f.recommendation}</Section>}
      {f.sources?.length > 0 && (
        <div>
          <SectionTitle>{t('Reported by')}</SectionTitle>
          <div className="space-y-1">
            {f.sources.map((s) => (
              <div key={s.providerId + s.model} className="flex items-center justify-between rounded border border-line bg-elev px-2 py-1 text-[11px]">
                <span className="text-fg">
                  {s.providerName} <span className="text-faint">· {s.model}</span>
                </span>
                <span className="tabular-nums text-dim">{Math.round(s.confidence * 100)}%</span>
              </div>
            ))}
          </div>
          {f.sources.length > 1 && <p className="mt-1 text-[11px] text-faint">{t('Agreement between models is a signal, not proof.')}</p>}
        </div>
      )}

      {!readOnly && !decided && (
        <>
          <div>
            <div className="mb-1 flex items-center justify-between">
              <SectionTitle>{t('Comment to publish')}</SectionTitle>
              {!editing && (
                <button onClick={() => setEditing(true)} className="flex items-center gap-1 text-[11px] text-accent-2 hover:underline">
                  <Pencil className="size-3" /> Edit
                </button>
              )}
            </div>
            {editing ? (
              <div className="space-y-2">
                <Textarea rows={8} value={body} onChange={(e) => setBody(e.target.value)} className="font-mono text-[12px]" />
                <div className="flex justify-end gap-2">
                  <Button size="sm" variant="ghost" onClick={() => setEditing(false)}>
                    {t('Cancel')}
                  </Button>
                  <Button size="sm" variant="primary" onClick={() => { set({ commentBody: body }); setEditing(false); }}>
                    {t('Save comment')}
                  </Button>
                </div>
              </div>
            ) : (
              <pre className="max-h-48 overflow-y-auto whitespace-pre-wrap rounded-md border border-line bg-elev p-2.5 text-[12px] leading-relaxed text-dim">{f.commentBody || defaultBody(f)}</pre>
            )}
          </div>
          <div>
            <SectionTitle>{t('Severity')}</SectionTitle>
            <div className="flex flex-wrap gap-1">
              {SEVERITIES.map((s) => (
                <button key={s} onClick={() => set({ severity: s })} className={cn('rounded border px-1.5 py-0.5 text-[11px]', f.severity === s ? 'border-accent-2 text-fg' : 'border-line text-faint hover:text-dim')}>
                  {sevLabel(s)}
                </button>
              ))}
            </div>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Button variant={f.status === 'approved' ? 'primary' : 'secondary'} icon={Check} onClick={() => set({ status: f.status === 'approved' ? 'open' : 'approved' })}>
              {f.status === 'approved' ? t('Approved') : t('Approve')}
            </Button>
            <Button variant={f.status === 'rejected' ? 'danger' : 'secondary'} icon={X} onClick={() => set({ status: f.status === 'rejected' ? 'open' : 'rejected' })}>
              {f.status === 'rejected' ? t('Rejected') : t('Reject')}
            </Button>
            <Button variant="ghost" icon={EyeOff} onClick={() => set({ status: f.status === 'ignored' ? 'open' : 'ignored' })}>
              {f.status === 'ignored' ? t('Unignore') : t('Ignore')}
            </Button>
            <Button variant="ghost" icon={CircleCheck} onClick={() => set({ status: f.status === 'reviewed' ? 'open' : 'reviewed' })}>
              {f.status === 'reviewed' ? t('Unmark') : t('Mark reviewed')}
            </Button>
          </div>
        </>
      )}
    </div>
  );
}

function SectionTitle({ children }) {
  return <div className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-faint">{children}</div>;
}

function Section({ title, children }) {
  return (
    <div>
      <SectionTitle>{title}</SectionTitle>
      <p className="whitespace-pre-wrap text-[13px] leading-relaxed text-dim">{children}</p>
    </div>
  );
}

export function defaultBody(f) {
  if (!f) return '';
  let s = `**${f.title}** · ${f.severity} · \`${f.category}\`\n\n${f.description}`;
  if (f.impact) s += `\n\n**Impact:** ${f.impact}`;
  if (f.recommendation) s += `\n\n**Suggestion:** ${f.recommendation}`;
  return s;
}

export function SeverityBreakdown({ findings }) {
  const counts = SEVERITIES.map((s) => [s, findings.filter((f) => f.severity === s && !['rejected', 'ignored'].includes(f.status)).length]);
  const total = counts.reduce((n, [, c]) => n + c, 0) || 1;
  return (
    <div>
      <div className="flex h-2 overflow-hidden rounded-full bg-panel-2">
        {counts.map(([s, c]) => c > 0 && <div key={s} className={SEVERITY_DOT[s]} style={{ width: `${(c / total) * 100}%` }} />)}
      </div>
      <div className="mt-2 grid grid-cols-5 gap-1 text-center">
        {counts.map(([s, c]) => (
          <div key={s}>
            <div className="text-sm font-semibold tabular-nums text-fg">{c}</div>
            <div className="text-[10px] capitalize text-faint">{sevLabel(s)}</div>
          </div>
        ))}
      </div>
    </div>
  );
}
