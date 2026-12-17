// Demo mode for screenshots and UI work in a plain browser: `npm run dev`, then open
// http://localhost:1420/?demo. Uses data exported from a real review (scripts/export-demo-fixture.py)
// plus a few illustrative projects/jobs. Loaded only in development builds.
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import fixture from './fixture.json';
import { useApp } from '@/stores/appStore';

const now = Date.now();
const ago = (min) => new Date(now - min * 60000).toISOString();

const extraProjects = [
  { id: 'demo-gl', platform: 'gitlab', connectionId: 'demo-gl-conn', remoteId: '4211', name: 'invoice-app', namespace: 'platform/finance', defaultBranch: 'main', webUrl: 'https://gitlab.example.com/platform/finance/invoice-app', description: '.NET 9 invoicing API with EF Core', languages: ['C#', 'SQL'], visibility: 'private', favorite: true, localPath: null, createdAt: ago(9000), lastSyncedAt: ago(4) },
  { id: 'demo-web', platform: 'github', connectionId: fixture.connections[0]?.id, remoteId: '991', name: 'storefront-web', namespace: 'acme', defaultBranch: 'main', webUrl: 'https://github.com/acme/storefront-web', description: 'React storefront', languages: ['JavaScript', 'CSS'], visibility: 'private', favorite: false, localPath: null, createdAt: ago(7000), lastSyncedAt: ago(12) },
  { id: 'demo-local', platform: 'local', connectionId: null, remoteId: 'C:/src/billing-service', name: 'billing-service', namespace: '', defaultBranch: 'main', webUrl: null, description: null, languages: [], visibility: null, favorite: false, localPath: 'C:/src/billing-service', createdAt: ago(3000), lastSyncedAt: null },
];

const projects = [...fixture.projects, ...extraProjects];
const connections = [...fixture.connections, { id: 'demo-gl-conn', platform: 'gitlab', name: 'Company GitLab', baseUrl: 'https://gitlab.example.com', username: 'dev.team', status: 'connected', hasCredential: true, createdAt: ago(9000), updatedAt: ago(9000) }];
const providers = [
  ...fixture.providers,
  { id: 'demo-ollama', name: 'Ollama · qwen2.5-coder', kind: 'ollama', endpoint: 'http://localhost:11434', model: 'qwen2.5-coder:14b', options: {}, enabled: true, isDefault: false, hasCredential: false, locality: 'local', createdAt: ago(5000), updatedAt: ago(5000) },
  { id: 'demo-gemini', name: 'Gemini CLI', kind: 'gemini_cli', endpoint: null, model: 'pro', options: {}, enabled: true, isDefault: false, hasCredential: false, locality: 'remote', createdAt: ago(5000), updatedAt: ago(5000) },
];
const exec0 = fixture.executions[0];
const executions = [
  ...fixture.executions.map((e) => e.execution),
  { ...exec0.execution, id: 'demo-e2', projectId: 'demo-gl', projectName: 'invoice-app', requestNumber: 47, requestTitle: 'Invoice PDF export with discounts', models: ['Ollama · qwen2.5-coder:14b'], findingCount: 3, status: 'completed', startedAt: ago(55) },
  { ...exec0.execution, id: 'demo-e3', projectId: 'demo-web', projectName: 'storefront-web', requestNumber: 311, requestTitle: 'Cart: optimistic quantity updates', models: ['Gemini CLI · pro', 'Claude Code · sonnet'], findingCount: 4, status: 'completed', startedAt: ago(140) },
  { ...exec0.execution, id: 'demo-e4', projectId: 'demo-local', projectName: 'billing-service', requestNumber: null, requestTitle: 'Local changes: main → feature/retry-policy', models: ['Ollama · qwen2.5-coder:14b'], findingCount: 2, status: 'partially_completed', startedAt: ago(320) },
  { ...exec0.execution, id: 'demo-e5', projectId: 'demo-gl', projectName: 'invoice-app', requestNumber: 46, requestTitle: 'Tenant filter for invoice queries', models: ['Ollama · qwen2.5-coder:14b'], findingCount: 1, status: 'completed', startedAt: ago(1500) },
];
const jobs = [
  { id: 'j1', projectId: 'demo-gl', projectName: 'invoice-app', platform: 'gitlab', requestId: 'r1', requestNumber: 48, requestTitle: 'Add VAT rounding to invoice totals', headSha: 'a1b2c3d4e5', baseSha: null, trigger: 'new_commits', profileId: null, providerId: 'demo-ollama', model: 'qwen2.5-coder:14b', promptVersion: 'builtin-dotnet@1', fingerprint: 'f1e2d3c4b5a6', status: 'analyzing', priority: 3, createdAt: ago(2), startedAt: ago(1), completedAt: null, failureReason: null, executionId: null, logs: [] },
  { id: 'j2', projectId: 'demo-web', projectName: 'storefront-web', platform: 'github', requestId: 'r2', requestNumber: 312, requestTitle: 'Checkout: memoize cart totals', headSha: '9f8e7d6c5b', baseSha: null, trigger: 'opened', profileId: null, providerId: 'demo-gemini', model: 'pro', promptVersion: 'builtin-react@1', fingerprint: 'aa11bb22cc33', status: 'pending', priority: 5, createdAt: ago(1), startedAt: null, completedAt: null, failureReason: null, executionId: null, logs: [] },
  { id: 'j3', projectId: fixture.projects[0]?.id, projectName: fixture.projects[0]?.name, platform: 'github', requestId: fixture.requests[0]?.id, requestNumber: exec0?.execution.requestNumber ?? 1, requestTitle: exec0?.execution.requestTitle, headSha: exec0?.execution.headSha ?? '', baseSha: null, trigger: 'opened', profileId: null, providerId: fixture.providers[0]?.id, model: 'sonnet', promptVersion: 'builtin-general@1', fingerprint: 'dd44ee55ff66', status: 'completed', priority: 5, createdAt: ago(190), startedAt: ago(189), completedAt: ago(187), failureReason: null, executionId: exec0?.execution.id, logs: [] },
  { id: 'j4', projectId: 'demo-gl', projectName: 'invoice-app', platform: 'gitlab', requestId: 'r4', requestNumber: 45, requestTitle: 'Bump EF Core to 9.0.1', headSha: '1234abcd99', baseSha: null, trigger: 'opened', profileId: null, providerId: 'demo-ollama', model: 'qwen2.5-coder:14b', promptVersion: 'builtin-efcore@1', fingerprint: '77gg88hh', status: 'skipped', priority: 5, createdAt: ago(600), startedAt: ago(600), completedAt: ago(600), failureReason: 'author renovate[bot] is a bot', executionId: null, logs: [] },
];
const counts = { pending: 1, running: 1, completed: 14, failed: 0, awaitingApproval: 2, cancelled: 0, skipped: 3 };
const defaultSettings = (id) => ({
  review: { enabled: true, profileId: null, providerId: id === 'demo-gl' ? 'demo-ollama' : null, model: null, promptId: id === 'demo-gl' ? 'builtin-dotnet' : null, intensity: 'standard', minSeverity: 'low', minConfidence: 0.6, categories: [], includedPatterns: [], excludedPatterns: ['*.Designer.cs', 'bin/', 'obj/'], additionalProviderIds: [], multiAgentEnabled: false, maxConcurrentReviews: 1, profileRules: [], language: null, projectRules: id === 'demo-gl' ? 'Use async/await, never .Result\nPublic endpoints require [Authorize]\nNo raw SQL outside repositories' : '', extraPromptIds: id === 'demo-gl' ? ['builtin-api-security'] : [], promptMode: 'combined', effort: 'auto', lightModel: null, incremental: true, useProjectMemory: true, rememberRejections: true },
  automation: { enabled: id !== 'demo-local', paused: false, pollIntervalMinutes: 5, triggers: { onOpened: true, onNewCommits: true, onReopened: true, onReadyForReview: true, onLabelAdded: false, triggerLabels: [], onTargetBranchChanged: false, reviewExistingOnFirstSync: false }, ignoreDrafts: true, ignoreBots: true, ignoredAuthors: [], ignoredLabels: [], requiredLabels: [], allowedTargetBranches: ['main', 'development'], excludedTargetBranches: [], excludedSourceBranches: [], minChangedLines: null, maxChangedLines: 5000, autoRereview: true },
  publishing: { mode: id === 'demo-gl' ? 'selective' : 'manual', minConfidence: 0.8, critical: 'publish', high: 'publish', medium: 'require_approval', low: 'do_not_publish', informational: 'do_not_publish', allowedSeverities: ['critical', 'high'], maxComments: 15, publishSummary: true, autoPublishAcknowledged: id === 'demo-gl' },
});

const demoMemory = (id) => ({
  projectId: id,
  digest: '42 files · JavaScript 31, JSON 6, Markdown 5\nStack: Node.js, Express, Jest\nLayout:\n  src/ (28): routes 9, services 11, db 5, utils 3\n  tests/ (8)\n  docs/ (4)\nRoot: package.json, README.md, .eslintrc.json',
  languages: ['JavaScript'], frameworks: ['Node.js', 'Express', 'Jest'], fileCount: 42,
  notes: 'Services never call the DB directly; use repositories in src/db.', sourceRef: 'main', generatedAt: new Date(Date.now() - 2 * 86400000).toISOString(),
});

const demoLang = new URLSearchParams(window.location.search).get('lang');
let settings = { ...fixture.settings, automationPaused: false, ...(demoLang ? { language: demoLang } : {}) };

const handlers = {
  get_app_info: () => ({ version: '0.1.0', dataDir: 'C:/Users/you/AppData/Roaming/com.diffmind.desktop', logDir: 'C:/Users/you/AppData/Local/com.diffmind.desktop/logs', platform: 'windows' }),
  get_settings: () => settings,
  update_settings: ({ settings: s }) => (settings = { ...s, remoteConsents: settings.remoteConsents }),
  grant_remote_consent: () => settings,
  revoke_remote_consent: () => settings,
  get_statistics: () => ({ executions: 17, completed: 15, failed: 1, findings: 63, published: 41, bySeverity: [['critical', 6], ['high', 19], ['medium', 24], ['low', 11], ['informational', 3]], byCategory: [['bug', 22], ['security', 14], ['performance', 9], ['database', 8], ['reliability', 6], ['business_logic', 4]], recentDaily: Array.from({ length: 14 }, (_, i) => [new Date(now - (13 - i) * 86400000).toISOString().slice(0, 10), [1, 0, 2, 3, 1, 0, 0, 2, 4, 1, 3, 2, 1, 2][i]]) }),
  list_audit_log: () => [
    { id: 4, ts: ago(3), projectId: null, action: 'review.completed', detail: {} },
    { id: 3, ts: ago(185), projectId: null, action: 'publish.manual', detail: {} },
    { id: 2, ts: ago(190), projectId: null, action: 'review.completed', detail: {} },
    { id: 1, ts: ago(240), projectId: null, action: 'project.imported', detail: {} },
  ],
  read_logs: () => [],
  list_connections: () => connections,
  list_projects: () => projects,
  list_providers: () => providers,
  list_prompts: () => fixture.prompts,
  list_profiles: () => [{ id: 'p1', name: '.NET Backend Deep Review', description: 'EF Core, async and security focus', providerId: 'demo-ollama', model: null, promptId: 'builtin-dotnet', categories: ['bug', 'security', 'database', 'performance'], minSeverity: 'low', minConfidence: 0.6, intensity: 'deep', contextScope: 'surrounding', excludedFiles: [], instructions: null, commentFormat: null, version: 3, createdAt: ago(6000), updatedAt: ago(600) }],
  list_prompt_versions: ({ id }) => [{ promptId: id, version: 1, content: '', createdAt: ago(9000) }],
  get_project_settings: ({ id }) => defaultSettings(id),
  get_project_memory: ({ id }) => demoMemory(id),
  refresh_project_memory: ({ id }) => ({ ...demoMemory(id), generatedAt: new Date().toISOString() }),
  update_project_memory_notes: ({ id, notes }) => ({ ...demoMemory(id), notes }),
  list_review_requests: () => fixture.requests,
  refresh_requests: () => fixture.requests,
  get_review_request_detail: ({ projectId }) => ({ project: projects.find((p) => p.id === projectId) || projects[0], request: fixture.requests[0].request, diff: exec0.diff, comments: [], currentUser: connections[0]?.username }),
  list_executions: () => executions,
  get_execution: () => ({ ...exec0, project: projects[0], execution: { ...exec0.execution, meta: { effort: 'medium', effortReason: settings.language === 'en' ? '94 changed lines, risk score 2' : '94 değişen satır, risk puanı 2', promptNames: ['General Review', 'API Security Review'], promptMode: 'combined', incrementalFrom: null, skippedUnchangedFiles: 0, usedProjectMemory: true, estimatedInputTokens: 3180, inputTokens: 3412, outputTokens: 1270 }  } }),
  get_automation_overview: () => ({
    paused: settings.automationPaused,
    counts,
    activeProjects: 2,
    automatedProjects: 2,
    connections,
    providers,
    lastSyncAt: ago(4),
    nextSyncAt: new Date(now + 60000).toISOString(),
    projects: projects.filter((p) => p.platform !== 'local').map((p, i) => ({ project: p, enabled: true, paused: false, pollIntervalMinutes: 5, publishMode: p.id === 'demo-gl' ? 'selective' : 'manual', providerName: p.id === 'demo-gl' ? 'Ollama · qwen2.5-coder' : 'Claude Code', model: p.id === 'demo-gl' ? 'qwen2.5-coder:14b' : 'sonnet', lastPolledAt: ago(4 + i), lastSuccessAt: ago(4 + i), nextPollAt: new Date(now + (60 - i * 20) * 1000).toISOString(), lastError: null, counts: { ...counts, pending: i % 2, running: i === 0 ? 1 : 0 } })),
  }),
  list_jobs: () => jobs,
  get_job: ({ id }) => jobs.find((j) => j.id === id),
  detect_cli_agents: () => [
    { kind: 'claude_code', installed: true, path: 'claude', version: '2.1.345 (Claude Code)', models: ['sonnet', 'opus', 'haiku', 'fable'] },
    { kind: 'gemini_cli', installed: true, path: 'gemini', version: '0.42.0', models: ['auto', 'pro', 'flash', 'flash-lite'] },
    { kind: 'codex_cli', installed: false, path: null, version: null, models: [] },
  ],
  test_provider: () => ({ available: true, installed: true, version: '2.1.345 (Claude Code)', authenticated: true, authDetail: 'oturum yöntemi: claude.ai', locality: 'remote', message: null, models: ['sonnet', 'opus', 'haiku', 'fable'] }),
  preview_prompt: () => ({ system: '…', user: '…', layers: [] }),
};

export function installDemoIpc() {
  const theme = new URLSearchParams(window.location.search).get('theme');
  if (theme) {
    localStorage.setItem('diffmind-theme', theme);
    useApp.setState({ theme });
  }
  mockWindows('main');
  mockIPC((cmd, args) => {
    if (cmd.startsWith('plugin:')) return cmd.includes('is_enabled') ? false : null;
    const h = handlers[cmd];
    if (!h) return null;
    return JSON.parse(JSON.stringify(h(args || {})));
  });
}
