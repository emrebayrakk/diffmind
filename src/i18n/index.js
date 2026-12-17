// Minimal i18n: English source strings are the keys; dictionaries map them to other languages.
// Turkish is the default language. Missing keys fall back to English (tests guard completeness).
import { useCallback } from 'react';
import { useApp } from '@/stores/appStore';
import tr from './tr';

export const DEFAULT_LANGUAGE = 'tr';

export const LANGUAGES = [
  { value: 'tr', label: 'Türkçe' },
  { value: 'en', label: 'English' },
];

const DICTS = { tr };

export function currentLanguage() {
  return useApp.getState().settings?.language || DEFAULT_LANGUAGE;
}

export function translate(lang, key, vars) {
  let s = (DICTS[lang] && DICTS[lang][key]) || key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}

/** Non-hook translator (for toasts and helpers outside components). */
export function t(key, vars) {
  return translate(currentLanguage(), key, vars);
}

/** Hook: re-renders when the language changes. */
export function useT() {
  const lang = useApp((s) => s.settings?.language || DEFAULT_LANGUAGE);
  return useCallback((key, vars) => translate(lang, key, vars), [lang]);
}

export function useLanguage() {
  return useApp((s) => s.settings?.language || DEFAULT_LANGUAGE);
}
