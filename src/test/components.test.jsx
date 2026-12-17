import { describe, it, expect, vi, beforeEach } from 'vitest';
import { useApp } from '@/stores/appStore';
import { render, screen, fireEvent } from '@testing-library/react';
import { DiffViewer, toSplitRows } from '@/components/diff/DiffViewer';
import { FindingDetail, SeverityBreakdown, defaultBody } from '@/components/review/Findings';
import { TagInput, Switch } from '@/components/common/ui';
import { ConfirmDialog } from '@/components/common/Dialog';
import { SeverityBadge, LocalityBadge } from '@/components/common/domain';
import { timeAgo, labelize } from '@/utils/format';

const diff = {
  files: [
    {
      oldPath: 'src/app.js', newPath: 'src/app.js', status: 'modified', isBinary: false, patchMissing: false, additions: 2, deletions: 1, warnings: [],
      hunks: [{
        oldStart: 1, oldLines: 2, newStart: 1, newLines: 3, header: '',
        lines: [
          { kind: 'context', oldLine: 1, newLine: 1, content: 'const a = 1;', position: 1, noNewline: false },
          { kind: 'del', oldLine: 2, newLine: null, content: 'const b = 2;', position: 2, noNewline: false },
          { kind: 'add', oldLine: null, newLine: 2, content: 'const b = 3;', position: 3, noNewline: false },
          { kind: 'add', oldLine: null, newLine: 3, content: 'const c = 4;', position: 4, noNewline: false },
        ],
      }],
    },
  ],
};

const finding = {
  id: 'f1', severity: 'high', category: 'bug', title: 'Wrong constant', description: 'b changed unexpectedly', filePath: 'src/app.js', side: 'new',
  startLine: 2, endLine: 2, evidence: 'const b = 3;', evidenceVerified: true, impact: 'Breaks totals', recommendation: 'Revert to 2', confidence: 0.9,
  actionable: true, status: 'open', mapping: { path: 'src/app.js', side: 'new', line: 2, startLine: null, oldLine: null, newLine: 2, lineKind: 'add' },
  unmappedReason: null, sources: [{ providerId: 'p', providerName: 'Ollama', model: 'qwen', confidence: 0.9 }], commentBody: null, fingerprint: 'x', carriedOver: false,
};

// Component assertions below use English labels.
beforeEach(() => useApp.setState({ settings: { language: 'en' } }));

describe('DiffViewer', () => {
  it('renders lines with old/new numbers and inline findings', () => {
    render(<DiffViewer diff={diff} findings={[finding]} />);
    expect(screen.getByText('src/app.js')).toBeInTheDocument();
    expect(screen.getByText('Wrong constant')).toBeInTheDocument();
    expect(screen.getByText('1 findings')).toBeInTheDocument();
  });

  it('hides rejected findings inline', () => {
    render(<DiffViewer diff={diff} findings={[{ ...finding, status: 'rejected' }]} />);
    expect(screen.queryByText('Wrong constant')).not.toBeInTheDocument();
  });

  it('pairs deletions and additions for split view', () => {
    const rows = toSplitRows(diff.files[0].hunks[0].lines);
    expect(rows).toHaveLength(3);
    expect(rows[1].left.content).toBe('const b = 2;');
    expect(rows[1].right.content).toBe('const b = 3;');
    expect(rows[2].left).toBeNull();
  });

  it('shows empty state without files', () => {
    render(<DiffViewer diff={{ files: [] }} />);
    expect(screen.getByText('No file changes.')).toBeInTheDocument();
  });
});

describe('FindingDetail', () => {
  it('approves a finding', () => {
    const onUpdate = vi.fn();
    render(<FindingDetail f={finding} onUpdate={onUpdate} />);
    fireEvent.click(screen.getByText('Approve'));
    expect(onUpdate).toHaveBeenCalledWith('f1', { status: 'approved' });
  });

  it('edits the comment body', () => {
    const onUpdate = vi.fn();
    render(<FindingDetail f={finding} onUpdate={onUpdate} />);
    fireEvent.click(screen.getByText('Edit'));
    const ta = screen.getByDisplayValue(/Wrong constant/);
    fireEvent.change(ta, { target: { value: 'Custom body' } });
    fireEvent.click(screen.getByText('Save comment'));
    expect(onUpdate).toHaveBeenCalledWith('f1', { commentBody: 'Custom body' });
  });

  it('hides actions for published findings', () => {
    render(<FindingDetail f={{ ...finding, status: 'published' }} onUpdate={() => {}} />);
    expect(screen.queryByText('Approve')).not.toBeInTheDocument();
  });

  it('builds a default comment body', () => {
    expect(defaultBody(finding)).toContain('**Suggestion:** Revert to 2');
  });
});

describe('common components', () => {
  it('SeverityBreakdown ignores rejected findings', () => {
    render(<SeverityBreakdown findings={[finding, { ...finding, id: 'f2', status: 'rejected' }]} />);
    expect(screen.getAllByText('1').length).toBeGreaterThan(0);
  });

  it('TagInput adds and removes tags', () => {
    const onChange = vi.fn();
    const { rerender } = render(<TagInput value={['a']} onChange={onChange} placeholder="add" />);
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: 'b, c' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onChange).toHaveBeenCalledWith(['a', 'b', 'c']);
    rerender(<TagInput value={['a']} onChange={onChange} />);
    fireEvent.click(screen.getByLabelText('Remove a'));
    expect(onChange).toHaveBeenLastCalledWith([]);
  });

  it('Switch toggles', () => {
    const onChange = vi.fn();
    render(<Switch checked={false} onChange={onChange} label="Enable" />);
    fireEvent.click(screen.getByRole('switch'));
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it('ConfirmDialog requires typed confirmation', async () => {
    const onConfirm = vi.fn(() => Promise.resolve());
    render(<ConfirmDialog open onClose={() => {}} onConfirm={onConfirm} title="Delete all?" typeToConfirm="DELETE" confirmLabel="Do it" danger />);
    const btn = screen.getByText('Do it').closest('button');
    expect(btn).toBeDisabled();
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'DELETE' } });
    expect(btn).not.toBeDisabled();
  });

  it('badges render labels', () => {
    render(<><SeverityBadge severity="informational" /><LocalityBadge locality="local" kind="ollama" /><LocalityBadge locality="remote" kind="claude_code" /></>);
    expect(screen.getByText('Info')).toBeInTheDocument();
    expect(screen.getByText('Local inference')).toBeInTheDocument();
    expect(screen.getByText('Remote inference')).toBeInTheDocument();
  });
});

describe('format utils', () => {
  it('formats relative time and labels', () => {
    expect(timeAgo(new Date().toISOString())).toBe('just now');
    expect(timeAgo(null)).toBe('—');
    expect(labelize('awaiting_approval')).toBe('Awaiting Approval');
  });
});
