import { create } from 'zustand';
import { api } from '@/services/api';

let toastId = 0;

export const useToasts = create((set, get) => ({
  toasts: [],
  push: (toast) => {
    const id = ++toastId;
    set({ toasts: [...get().toasts, { id, kind: 'info', ...toast }] });
    setTimeout(() => get().dismiss(id), toast.duration ?? (toast.kind === 'error' ? 7000 : 4000));
    return id;
  },
  dismiss: (id) => set({ toasts: get().toasts.filter((x) => x.id !== id) }),
}));

export const toast = {
  success: (title, description) => useToasts.getState().push({ kind: 'success', title, description }),
  error: (title, description) => useToasts.getState().push({ kind: 'error', title, description: description?.message ?? description }),
  info: (title, description) => useToasts.getState().push({ kind: 'info', title, description }),
};

/** Run an async action and surface errors as toasts. Returns the result or undefined. */
export async function attempt(fn, errorTitle = 'Something went wrong') {
  try {
    return await fn();
  } catch (e) {
    toast.error(errorTitle, e?.message || String(e));
    return undefined;
  }
}

export const useApp = create((set, get) => ({
  settings: null,
  projects: [],
  providers: [],
  connections: [],
  loaded: false,
  theme: localStorage.getItem('diffmind-theme') || 'dark',

  setTheme: (theme) => {
    localStorage.setItem('diffmind-theme', theme);
    document.documentElement.classList.toggle('light', theme === 'light');
    document.documentElement.classList.toggle('dark', theme !== 'light');
    set({ theme });
  },

  bootstrap: async () => {
    get().setTheme(get().theme);
    const [settings, projects, providers, connections] = await Promise.all([
      api.getSettings().catch(() => null),
      api.listProjects().catch(() => []),
      api.listProviders().catch(() => []),
      api.listConnections().catch(() => []),
    ]);
    set({ settings, projects, providers, connections, loaded: true });
  },

  refreshProjects: async () => set({ projects: await api.listProjects() }),
  refreshProviders: async () => set({ providers: await api.listProviders() }),
  refreshConnections: async () => set({ connections: await api.listConnections() }),
  refreshSettings: async () => set({ settings: await api.getSettings() }),
  saveSettings: async (patch) => {
    const next = await api.updateSettings({ ...get().settings, ...patch });
    set({ settings: next });
    return next;
  },
}));
