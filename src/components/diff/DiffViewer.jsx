import { memo, useEffect, useMemo, useState } from 'react';
import hljs from 'highlight.js/lib/common';
import { ChevronDown, ChevronRight, FileCode, FileX, FilePlus, ArrowRight } from 'lucide-react';
import { cn, languageForPath, labelize } from '@/utils/format';
import { SeverityBadge } from '@/components/common/domain';
import { Badge } from '@/components/common/ui';
import { t } from '@/i18n';

function highlightLine(content, lang) {
  if (!lang || !hljs.getLanguage(lang)) return null;
  try {
    return hljs.highlight(content, { language: lang, ignoreIllegals: true }).value;
  } catch {
    return null;
  }
}

function Code({ content, lang }) {
  const html = useMemo(() => highlightLine(content, lang), [content, lang]);
  if (html == null) return <span>{content || ' '}</span>;
  // highlight.js escapes the source; output only contains its own span markup.
  return <span className="hljs" dangerouslySetInnerHTML={{ __html: html || ' ' }} />;
}

export function filePath(f) {
  return f.newPath || f.oldPath || '';
}

export function lineAnchor(path, side, line) {
  return `L-${encodeURIComponent(path)}-${side}-${line}`;
}

/** Pair deleted and added lines for split view. */
export function toSplitRows(lines) {
  const rows = [];
  let i = 0;
  while (i < lines.length) {
    const l = lines[i];
    if (l.kind === 'context') {
      rows.push({ left: l, right: l });
      i++;
      continue;
    }
    const dels = [];
    const adds = [];
    while (i < lines.length && lines[i].kind === 'del') dels.push(lines[i++]);
    while (i < lines.length && lines[i].kind === 'add') adds.push(lines[i++]);
    const n = Math.max(dels.length, adds.length);
    for (let k = 0; k < n; k++) rows.push({ left: dels[k] || null, right: adds[k] || null });
  }
  return rows;
}

function InlineFindings({ findings, selectedId, onSelect }) {
  if (!findings?.length) return null;
  return (
    <div className="space-y-1.5 border-y border-line bg-panel/80 px-3 py-2 font-sans">
      {findings.map((f) => (
        <button
          key={f.id}
          onClick={() => onSelect?.(f.id)}
          className={cn('block w-full rounded-md border bg-elev px-3 py-2 text-left transition-colors', selectedId === f.id ? 'border-accent-2' : 'border-line hover:border-line-strong')}
        >
          <div className="flex items-center gap-2">
            <SeverityBadge severity={f.severity} />
            <span className="truncate text-[13px] font-medium text-fg">{f.title}</span>
            {f.status !== 'open' && <Badge className="ml-auto">{labelize(f.status)}</Badge>}
          </div>
          <p className="mt-1 line-clamp-2 text-xs text-dim">{f.description}</p>
        </button>
      ))}
    </div>
  );
}

function findingsForLine(map, path, side, line) {
  return map.get(`${path}|${side}|${line}`);
}

const Gutter = ({ n, className }) => <span className={cn('gutter w-11 shrink-0 select-none px-2 text-right text-faint', className)}>{n ?? ''}</span>;

const UnifiedHunk = memo(function UnifiedHunk({ hunk, path, lang, findingMap, selectedId, onSelect }) {
  return (
    <>
      <div className="diff-hunk flex px-2 py-0.5 text-[11px] text-accent-2">
        @@ -{hunk.oldStart},{hunk.oldLines} +{hunk.newStart},{hunk.newLines} @@ <span className="ml-2 truncate text-faint">{hunk.header}</span>
      </div>
      {hunk.lines.map((l, i) => {
        const side = l.kind === 'del' ? 'old' : 'new';
        const ln = side === 'old' ? l.oldLine : l.newLine;
        const fs = findingsForLine(findingMap, path, side, ln);
        return (
          <div key={i}>
            <div id={lineAnchor(path, side, ln)} className={cn('flex leading-[20px]', l.kind === 'add' && 'diff-add', l.kind === 'del' && 'diff-del', fs && 'ring-1 ring-inset ring-warn/40')}>
              <Gutter n={l.oldLine} />
              <Gutter n={l.newLine} />
              <span className="w-5 shrink-0 select-none text-center text-faint">{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ''}</span>
              <span className="whitespace-pre pr-6">
                <Code content={l.content} lang={lang} />
              </span>
            </div>
            {fs && <InlineFindings findings={fs} selectedId={selectedId} onSelect={onSelect} />}
          </div>
        );
      })}
    </>
  );
});

const SplitHunk = memo(function SplitHunk({ hunk, path, lang, findingMap, selectedId, onSelect }) {
  const rows = useMemo(() => toSplitRows(hunk.lines), [hunk]);
  return (
    <>
      <div className="diff-hunk flex px-2 py-0.5 text-[11px] text-accent-2">
        @@ -{hunk.oldStart},{hunk.oldLines} +{hunk.newStart},{hunk.newLines} @@ <span className="ml-2 truncate text-faint">{hunk.header}</span>
      </div>
      {rows.map((r, i) => {
        const fl = r.left && r.left.kind === 'del' ? findingsForLine(findingMap, path, 'old', r.left.oldLine) : null;
        const fr = r.right ? findingsForLine(findingMap, path, 'new', r.right.newLine) : null;
        const cell = (l, side) => (
          <div
            id={l ? lineAnchor(path, side, side === 'old' ? l.oldLine : l.newLine) : undefined}
            className={cn('flex min-w-0 flex-1 leading-[20px]', !l && 'bg-panel-2/40', l?.kind === 'add' && 'diff-add', l?.kind === 'del' && 'diff-del')}
          >
            <Gutter n={l ? (side === 'old' ? l.oldLine : l.newLine) : null} />
            <span className="overflow-hidden whitespace-pre pr-3">{l && <Code content={l.content} lang={lang} />}</span>
          </div>
        );
        return (
          <div key={i}>
            <div className="flex divide-x divide-line">
              {cell(r.left, 'old')}
              {cell(r.right, 'new')}
            </div>
            {(fl || fr) && <InlineFindings findings={[...(fl || []), ...(fr || [])]} selectedId={selectedId} onSelect={onSelect} />}
          </div>
        );
      })}
    </>
  );
});

function FileSection({ file, mode, findingMap, selectedId, onSelect, defaultOpen, forceOpen, coverage }) {
  const [open, setOpen] = useState(defaultOpen);
  useEffect(() => {
    if (forceOpen) setOpen(true);
  }, [forceOpen]);
  const path = filePath(file);
  const lang = languageForPath(path);
  const Icon = file.status === 'added' ? FilePlus : file.status === 'deleted' ? FileX : FileCode;
  const count = useMemo(() => {
    let n = 0;
    findingMap.forEach((v, k) => {
      if (k.startsWith(path + '|')) n += v.length;
    });
    return n;
  }, [findingMap, path]);
  return (
    <div id={`file-${encodeURIComponent(path)}`} className="overflow-hidden rounded-lg border border-line bg-panel">
      <button onClick={() => setOpen(!open)} className="sticky top-0 z-10 flex w-full items-center gap-2 border-b border-line bg-panel-2 px-3 py-2 text-left">
        {open ? <ChevronDown className="size-3.5 text-faint" /> : <ChevronRight className="size-3.5 text-faint" />}
        <Icon className="size-3.5 text-dim" />
        <span className="truncate font-mono text-xs text-fg">
          {file.status === 'renamed' && file.oldPath && (
            <span className="text-faint">
              {file.oldPath} <ArrowRight className="inline size-3" />{' '}
            </span>
          )}
          {path}
        </span>
        {count > 0 && <Badge tone="warn">{t('{n} findings', { n: count })}</Badge>}
        {coverage && !coverage.analyzed && <Badge>{coverage.reason?.startsWith('excluded') ? t('excluded') : t('not analyzed')}</Badge>}
        <span className="ml-auto flex shrink-0 gap-2 font-mono text-[11px]">
          <span className="text-ok">+{file.additions}</span>
          <span className="text-danger">−{file.deletions}</span>
        </span>
      </button>
      {open && (
        <div className="overflow-x-auto bg-elev font-mono text-[12px]">
          {file.isBinary && <div className="px-4 py-3 font-sans text-xs text-faint">{t('Binary file — not shown.')}</div>}
          {file.patchMissing && <div className="px-4 py-3 font-sans text-xs text-faint">{t('The hosting platform did not provide this diff (too large or collapsed).')}</div>}
          <div className="min-w-fit">
            {file.hunks.map((h, i) =>
              mode === 'split' ? (
                <SplitHunk key={i} hunk={h} path={path} lang={lang} findingMap={findingMap} selectedId={selectedId} onSelect={onSelect} />
              ) : (
                <UnifiedHunk key={i} hunk={h} path={path} lang={lang} findingMap={findingMap} selectedId={selectedId} onSelect={onSelect} />
              ),
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * Renders a ParsedDiff (from the Rust parser, so line numbers match the line mapper exactly).
 * Findings with a validated `mapping` are attached inline at their side/line.
 */
export function DiffViewer({ diff, findings = [], mode = 'unified', selectedId, onSelectFinding, coverage = [], focusPath }) {
  const findingMap = useMemo(() => {
    const m = new Map();
    for (const f of findings) {
      if (!f.mapping || ['rejected', 'ignored'].includes(f.status)) continue;
      const key = `${f.mapping.path}|${f.mapping.side}|${f.mapping.line}`;
      m.set(key, [...(m.get(key) || []), f]);
    }
    return m;
  }, [findings]);
  const files = diff?.files || [];
  const covMap = useMemo(() => new Map(coverage.map((c) => [c.path, c])), [coverage]);
  if (!files.length) return <div className="px-4 py-10 text-center text-xs text-faint">{t('No file changes.')}</div>;
  const bigDiff = files.reduce((n, f) => n + f.additions + f.deletions, 0) > 4000;
  return (
    <div className="space-y-3">
      {files.map((f) => {
        const p = filePath(f);
        const hasFindings = [...findingMap.keys()].some((k) => k.startsWith(p + '|'));
        return (
          <FileSection
            key={p}
            file={f}
            mode={mode}
            findingMap={findingMap}
            selectedId={selectedId}
            onSelect={onSelectFinding}
            coverage={covMap.get(p)}
            defaultOpen={!bigDiff || hasFindings || f.additions + f.deletions < 300}
            forceOpen={focusPath === p}
          />
        );
      })}
    </div>
  );
}
