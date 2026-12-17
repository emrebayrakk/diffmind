// Thin wrappers around Tauri IPC. The frontend never talks to GitHub, GitLab or AI providers
// directly and never receives tokens or API keys — only `hasCredential` flags.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export class ApiError extends Error {
  constructor(kind, message) {
    super(message);
    this.kind = kind;
  }
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    if (e && typeof e === 'object' && 'message' in e) throw new ApiError(e.kind || 'error', e.message);
    throw new ApiError('error', String(e));
  }
}

export const api = {
  // app & settings
  appInfo: () => call('get_app_info'),
  getSettings: () => call('get_settings'),
  updateSettings: (settings) => call('update_settings', { settings }),
  grantConsent: (providerId) => call('grant_remote_consent', { providerId }),
  revokeConsent: (providerId) => call('revoke_remote_consent', { providerId }),
  statistics: () => call('get_statistics'),
  auditLog: (projectId, limit) => call('list_audit_log', { projectId, limit }),
  readLogs: (lines) => call('read_logs', { lines }),
  exportConfig: () => call('export_config'),
  importConfig: (jsonText) => call('import_config', { jsonText }),
  clearHistory: (projectId) => call('clear_history', { projectId }),
  clearSourceCache: () => call('clear_source_cache'),
  deleteAllData: (confirm) => call('delete_all_data', { confirm }),

  // connections & projects
  listConnections: () => call('list_connections'),
  createConnection: (input) => call('create_connection', { input }),
  updateConnection: (id, input) => call('update_connection', { id, input }),
  deleteConnection: (id) => call('delete_connection', { id }),
  testConnection: (id) => call('test_connection', { id }),
  listRemoteRepos: (connectionId, search) => call('list_remote_repositories', { connectionId, search }),
  listProjects: () => call('list_projects'),
  importProject: (connectionId, repo) => call('import_project', { connectionId, repo }),
  addLocalProject: (path) => call('add_local_project', { path }),
  deleteProject: (id) => call('delete_project', { id }),
  setFavorite: (id, favorite) => call('set_project_favorite', { id, favorite }),
  getProjectSettings: (id) => call('get_project_settings', { id }),
  updateProjectSettings: (id, settings) => call('update_project_settings', { id, settings }),
  getProjectMemory: (id) => call('get_project_memory', { id }),
  refreshProjectMemory: (id) => call('refresh_project_memory', { id }),
  updateProjectMemoryNotes: (id, notes) => call('update_project_memory_notes', { id, notes }),
  refreshRequests: (projectId, state) => call('refresh_requests', { projectId, state }),
  listRequests: (projectId, state) => call('list_review_requests', { projectId, state }),
  requestDetail: (projectId, number) => call('get_review_request_detail', { projectId, number }),
  localRepoInfo: (path) => call('local_repo_info', { path }),
  localDiff: (path, mode) => call('local_diff', { path, mode }),

  // AI
  listProviders: () => call('list_providers'),
  createProvider: (input) => call('create_provider', { input }),
  updateProvider: (id, input) => call('update_provider', { id, input }),
  deleteProvider: (id) => call('delete_provider', { id }),
  testProvider: (id) => call('test_provider', { id }),
  providerModels: (id, refresh) => call('list_provider_models', { id, refresh }),
  detectCliAgents: () => call('detect_cli_agents'),
  listPrompts: () => call('list_prompts'),
  createPrompt: (input) => call('create_prompt', { input }),
  updatePrompt: (id, input) => call('update_prompt', { id, input }),
  deletePrompt: (id) => call('delete_prompt', { id }),
  duplicatePrompt: (id) => call('duplicate_prompt', { id }),
  setPromptEnabled: (id, enabled) => call('set_prompt_enabled', { id, enabled }),
  setDefaultPrompt: (id) => call('set_default_prompt', { id }),
  promptVersions: (id) => call('list_prompt_versions', { id }),
  previewPrompt: (input) => call('preview_prompt', { input }),
  exportPrompts: (ids) => call('export_prompts', { ids }),
  importPrompts: (jsonText) => call('import_prompts', { jsonText }),
  listProfiles: () => call('list_profiles'),
  saveProfile: (id, input) => call('save_profile', { id, input }),
  deleteProfile: (id) => call('delete_profile', { id }),

  // reviews
  startReview: (projectId, number, overrides) => call('start_review', { projectId, number, overrides }),
  startLocalReview: (projectId, mode, overrides) => call('start_local_review', { projectId, mode, overrides }),
  cancelReview: (runId) => call('cancel_review', { runId }),
  listExecutions: (filter) => call('list_executions', { filter }),
  getExecution: (id) => call('get_execution', { id }),
  updateFinding: (id, patch) => call('update_finding', { id, patch }),
  publishFindings: (executionId, findingIds, includeSummary) => call('publish_findings', { executionId, findingIds, includeSummary }),

  // automation
  automationOverview: () => call('get_automation_overview'),
  listJobs: (filter) => call('list_jobs', { filter }),
  getJob: (id) => call('get_job', { id }),
  cancelJob: (id) => call('cancel_job', { id }),
  retryJob: (id) => call('retry_job', { id }),
  retryFailedJobs: (projectId) => call('retry_failed_jobs', { projectId }),
  setJobPriority: (id, priority) => call('set_job_priority', { id, priority }),
  setAutomationPaused: (paused) => call('set_automation_paused', { paused }),
  setProjectPaused: (projectId, paused) => call('set_project_paused', { projectId, paused }),
  pollNow: (projectId) => call('poll_project_now', { projectId }),
  queueReview: (projectId, number, force) => call('queue_review', { projectId, number, force }),
};

export function onEvent(name, handler) {
  let unlisten = null;
  let cancelled = false;
  listen(name, (e) => handler(e.payload)).then((u) => {
    if (cancelled) u();
    else unlisten = u;
  }).catch(() => {});
  return () => {
    cancelled = true;
    if (unlisten) unlisten();
  };
}

export const EVENTS = {
  jobUpdated: 'automation://job-updated',
  automationStatus: 'automation://status',
  reviewProgress: 'review://progress',
  reviewCompleted: 'review://completed',
  syncCompleted: 'sync://completed',
};
