import { describe, it, expect, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import { collectKeys } from '../../scripts/i18n-keys.mjs';
import tr from '@/i18n/tr';
import { translate, t, LANGUAGES, DEFAULT_LANGUAGE } from '@/i18n';
import { useApp } from '@/stores/appStore';
import { FindingDetail } from '@/components/review/Findings';
import { labelize, timeAgo } from '@/utils/format';

describe('i18n', () => {
  beforeEach(() => useApp.setState({ settings: null }));

  it('Turkish is the default language', () => {
    expect(DEFAULT_LANGUAGE).toBe('tr');
    expect(LANGUAGES.map((l) => l.value)).toEqual(['tr', 'en']);
    expect(t('Dashboard')).toBe('Kontrol paneli');
  });

  it('every UI string has a Turkish translation', () => {
    const missing = collectKeys('src').filter((k) => !(k in tr));
    expect(missing).toEqual([]);
  });

  it('interpolates variables and falls back to English', () => {
    expect(translate('tr', '{n} findings', { n: 3 })).toBe('3 bulgu');
    expect(translate('en', '{n} findings', { n: 3 })).toBe('3 findings');
    expect(translate('tr', 'Some unknown text')).toBe('Some unknown text');
  });

  it('translates enum labels and relative times', () => {
    expect(labelize('awaiting_approval')).toBe('Onay bekliyor');
    expect(timeAgo(new Date(Date.now() - 5 * 60000).toISOString())).toBe('5 dk önce');
    useApp.setState({ settings: { language: 'en' } });
    expect(labelize('awaiting_approval')).toBe('Awaiting Approval');
    expect(timeAgo(new Date(Date.now() - 5 * 60000).toISOString())).toBe('5 min ago');
  });

  it('renders components in Turkish', () => {
    const f = { id: 'f1', severity: 'high', category: 'bug', title: 'X', description: 'd', filePath: 'a.js', side: 'new', startLine: 1, endLine: 1, evidence: '', evidenceVerified: false, impact: '', recommendation: '', confidence: 0.8, actionable: true, status: 'open', mapping: null, unmappedReason: null, sources: [], commentBody: null, fingerprint: 'x', carriedOver: false };
    render(<FindingDetail f={f} onUpdate={() => {}} />);
    expect(screen.getByText('Onayla')).toBeInTheDocument();
    expect(screen.getByText('Reddet')).toBeInTheDocument();
  });
});
