// Small domain-specific presentational components shared across pages.
import { Cloud, Cpu, HardDrive, ShieldCheck, Terminal, ShieldAlert } from 'lucide-react';
import { Badge, Tooltip } from './ui';
import { cn, labelize, sevLabel } from '@/utils/format';
import { t } from '@/i18n';

const SEV = {
  critical: 'bg-danger/15 text-danger border-danger/35',
  high: 'bg-[#ff8a4c]/14 text-[#ff8a4c] border-[#ff8a4c]/35',
  medium: 'bg-warn/14 text-warn border-warn/35',
  low: 'bg-accent-2/12 text-accent-2 border-accent-2/30',
  informational: 'bg-panel-2 text-dim border-line',
};

export function SeverityBadge({ severity, className }) {
  return <span className={cn('inline-flex h-5 items-center rounded border px-1.5 text-[10px] font-semibold uppercase tracking-wide', SEV[severity] || SEV.informational, className)}>{sevLabel(severity)}</span>;
}

export const SEVERITY_DOT = { critical: 'bg-danger', high: 'bg-[#ff8a4c]', medium: 'bg-warn', low: 'bg-accent-2', informational: 'bg-faint' };

const JOB_TONE = {
  pending: 'neutral', fetching: 'blue', preparing: 'blue', analyzing: 'blue', validating: 'blue', publishing: 'blue',
  awaiting_approval: 'warn', completed: 'ok', partially_completed: 'warn', skipped: 'neutral', failed: 'danger', cancelled: 'neutral',
  running: 'blue', stale: 'warn',
};

export function StatusBadge({ status }) {
  const running = ['fetching', 'preparing', 'analyzing', 'validating', 'publishing', 'running'].includes(status);
  return (
    <Badge tone={JOB_TONE[status] || 'neutral'}>
      {running && <span className="size-1.5 animate-pulse rounded-full bg-current" />}
      {labelize(status)}
    </Badge>
  );
}

export function PlatformBadge({ platform, className }) {
  const map = { github: ['GitHub', 'bg-[#8b949e]/15 text-fg border-line'], gitlab: ['GitLab', 'bg-[#fc6d26]/14 text-[#fc8a50] border-[#fc6d26]/30'], local: [t('Local'), 'bg-accent/10 text-accent border-accent/25'] };
  const [label, tone] = map[platform] || [platform, ''];
  return <span className={cn('inline-flex h-5 items-center rounded border px-1.5 text-[10px] font-semibold uppercase tracking-wide', tone, className)}>{label}</span>;
}

export function LocalityBadge({ locality, kind }) {
  const isCli = ['claude_code', 'gemini_cli', 'codex_cli', 'generic_cli'].includes(kind);
  if (locality === 'local')
    return (
      <Tooltip content={t('Verified loopback endpoint — inference runs on this computer')}>
        <Badge tone="ok" icon={ShieldCheck}>{t('Local inference')}</Badge>
      </Tooltip>
    );
  if (locality === 'unverified')
    return (
      <Tooltip content={t('Cannot be verified as local; treated as remote')}>
        <Badge tone="warn" icon={ShieldAlert}>{t('Unverified')}</Badge>
      </Tooltip>
    );
  return (
    <Tooltip content={isCli ? t('Runs locally but sends prompts to a remote model provider') : t('Sends code context to a remote API')}>
      <Badge tone="blue" icon={Cloud}>{t('Remote inference')}</Badge>
    </Tooltip>
  );
}

export const PROVIDER_KINDS = [
  { value: 'claude_code', label: 'Claude Code CLI', category: 'cli', icon: Terminal },
  { value: 'gemini_cli', label: 'Gemini CLI', category: 'cli', icon: Terminal },
  { value: 'codex_cli', label: 'OpenAI Codex CLI', category: 'cli', icon: Terminal },
  { value: 'generic_cli', label: 'Custom CLI agent', category: 'cli', icon: Terminal },
  { value: 'openai', label: 'OpenAI API', category: 'api', icon: Cloud },
  { value: 'anthropic', label: 'Anthropic API', category: 'api', icon: Cloud },
  { value: 'gemini', label: 'Google Gemini API', category: 'api', icon: Cloud },
  { value: 'openai_compatible', label: 'OpenAI-compatible API', category: 'api', icon: Cloud },
  { value: 'ollama', label: 'Ollama', category: 'local', icon: HardDrive },
  { value: 'lm_studio', label: 'LM Studio', category: 'local', icon: HardDrive },
  { value: 'local_endpoint', label: 'Local inference endpoint', category: 'local', icon: Cpu },
];

export const kindLabel = (k) => PROVIDER_KINDS.find((x) => x.value === k)?.label ? t(PROVIDER_KINDS.find((x) => x.value === k).label) : k;
export const kindIcon = (k) => PROVIDER_KINDS.find((x) => x.value === k)?.icon || Cpu;
