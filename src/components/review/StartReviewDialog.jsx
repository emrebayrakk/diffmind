import { useEffect, useMemo, useState } from 'react';
import { Cloud, ShieldCheck, ShieldAlert, Sparkles } from 'lucide-react';
import { api } from '@/services/api';
import { useApp, attempt } from '@/stores/appStore';
import { Modal } from '@/components/common/Dialog';
import { Button, Field, Input, Select, Checkbox, Badge, Segmented } from '@/components/common/ui';
import { labelize } from '@/utils/format';
import { LocalityBadge, kindLabel } from '@/components/common/domain';
import { t } from '@/i18n';

/**
 * Lets the user pick provider(s)/model/profile/prompt for one review without changing project
 * defaults, and collects explicit consent before code is sent to a remote AI provider.
 */
export function StartReviewDialog({ open, onClose, projectId, onStart, title = t('Start AI review') }) {
  const { providers, settings, refreshSettings } = useApp();
  const [projectSettings, setProjectSettings] = useState(null);
  const [profiles, setProfiles] = useState([]);
  const [prompts, setPrompts] = useState([]);
  const [providerIds, setProviderIds] = useState([]);
  const [model, setModel] = useState('');
  const [profileId, setProfileId] = useState(null);
  const [promptId, setPromptId] = useState(null);
  const [extraIds, setExtraIds] = useState([]);
  const [effort, setEffort] = useState('auto');
  const [consent, setConsent] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setConsent(false);
    api.getProjectSettings(projectId).then((s) => {
      setProjectSettings(s);
      const primary = s.review.providerId || providers.find((p) => p.isDefault)?.id || providers[0]?.id;
      const extra = s.review.multiAgentEnabled ? s.review.additionalProviderIds : [];
      setProviderIds([primary, ...extra].filter(Boolean));
      setModel(s.review.model || '');
      setProfileId(s.review.profileId);
      setPromptId(s.review.promptId);
      setExtraIds(s.review.extraPromptIds || []);
      setEffort(s.review.effort || 'auto');
    });
    api.listProfiles().then(setProfiles).catch(() => {});
    api.listPrompts().then(setPrompts).catch(() => {});
  }, [open, projectId, providers]);

  const selected = providers.filter((p) => providerIds.includes(p.id));
  const strict = settings?.privacyMode === 'strict_local';
  const blocked = strict ? selected.filter((p) => p.locality !== 'local') : [];
  const needConsent = useMemo(() => selected.filter((p) => p.locality !== 'local' && !(settings?.remoteConsents || []).includes(p.id)), [selected, settings]);
  const canStart = selected.length > 0 && blocked.length === 0 && (needConsent.length === 0 || consent);

  const start = async () => {
    setBusy(true);
    try {
      for (const p of needConsent) await api.grantConsent(p.id);
      if (needConsent.length) await refreshSettings();
      const overrides = { providerIds, model: model || null, profileId, promptId, extraPromptIds: extraIds.filter((x) => x !== promptId), effort };
      const ok = await attempt(() => onStart(overrides), t('Could not start review'));
      if (ok !== undefined) onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      description={t('These choices apply to this review only; project defaults are not changed.')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>{t('Cancel')}</Button>
          <Button variant="primary" icon={Sparkles} disabled={!canStart} loading={busy} onClick={start}>{t('Start review')}</Button>
        </>
      }
    >
      {providers.length === 0 ? (
        <p className="text-[13px] text-dim">{t('No AI providers configured. Add one in AI Management.')}</p>
      ) : (
        <div className="space-y-4">
          <Field label={t('AI providers')} hint={t('Select more than one for a multi-agent review.')}>
            <div className="space-y-1.5 rounded-md border border-line p-2">
              {providers.filter((p) => p.enabled).map((p) => (
                <div key={p.id} className="flex items-center justify-between gap-2">
                  <Checkbox
                    label={
                      <span>
                        {p.name} <span className="text-faint">· {kindLabel(p.kind)}{p.model ? ` · ${p.model}` : ''}</span>
                      </span>
                    }
                    checked={providerIds.includes(p.id)}
                    onChange={(v) => setProviderIds(v ? [...providerIds, p.id] : providerIds.filter((x) => x !== p.id))}
                  />
                  <LocalityBadge locality={p.locality} kind={p.kind} />
                </div>
              ))}
            </div>
          </Field>
          <div className="grid grid-cols-3 gap-3">
            <Field label={t('Model (primary provider)')}>
              <Input value={model} onChange={(e) => setModel(e.target.value)} placeholder={selected[0]?.model || t('default')} />
            </Field>
            <Field label={t('Review profile')}>
              <Select value={profileId} onChange={setProfileId} placeholder={t('project default')} options={profiles.map((p) => ({ value: p.id, label: p.name }))} />
            </Field>
            <Field label={t('Prompt')}>
              <Select value={promptId} onChange={setPromptId} placeholder={t('project default')} options={prompts.filter((p) => p.enabled).map((p) => ({ value: p.id, label: p.name }))} />
            </Field>
          </div>
          {prompts.filter((p) => p.enabled && p.id !== promptId).length > 0 && (
            <Field label={t('Additional prompts')}>
              <div className="grid grid-cols-2 gap-x-4 gap-y-1.5 rounded-md border border-line p-2">
                {prompts.filter((p) => p.enabled && p.id !== promptId).map((p) => (
                  <Checkbox key={p.id} label={p.name} checked={extraIds.includes(p.id)} onChange={(v) => setExtraIds(v ? [...extraIds, p.id] : extraIds.filter((x) => x !== p.id))} />
                ))}
              </div>
            </Field>
          )}
          <Field label={t('Effort')} hint={effort === 'auto' ? t('Chosen from the size and risk of the change.') : null}>
            <Segmented value={effort} onChange={setEffort} options={['auto', 'low', 'medium', 'high'].map((x) => ({ value: x, label: labelize(x) }))} />
          </Field>
          {blocked.length > 0 && (
            <div className="flex gap-2 rounded-md border border-danger/30 bg-danger/10 p-3 text-xs text-danger">
              <ShieldAlert className="size-4 shrink-0" />
              {t('Strict Local Inference Mode is on. These providers are not verified local endpoints and cannot be used: {names}', { names: blocked.map((p) => p.name).join(', ') })}
            </div>
          )}
          {needConsent.length > 0 && blocked.length === 0 && (
            <div className="rounded-md border border-accent-2/30 bg-accent-2/8 p-3 text-xs text-dim">
              <div className="flex gap-2">
                <Cloud className="size-4 shrink-0 text-accent-2" />
                <div className="space-y-2">
                  <p>
                    {t('The diff, surrounding code and PR/MR description from this repository will be sent to:')}{' '}
                    {needConsent.map((p) => (
                      <Badge key={p.id} tone="blue" className="mx-0.5">{p.name}{p.model ? ` · ${p.model}` : ''}</Badge>
                    ))}
                    {t('CLI agents run locally but use their remote model provider.')}
                  </p>
                  <Checkbox checked={consent} onChange={setConsent} label={<span className="text-fg">{t('I consent to send this repository\'s code context to these providers')}</span>} />
                </div>
              </div>
            </div>
          )}
          {needConsent.length === 0 && blocked.length === 0 && selected.every((p) => p.locality === 'local') && selected.length > 0 && (
            <div className="flex items-center gap-2 text-xs text-ok">
              <ShieldCheck className="size-4" /> {t('Inference stays on this computer.')}
            </div>
          )}
          {projectSettings && null}
        </div>
      )}
    </Modal>
  );
}
