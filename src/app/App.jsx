import { useEffect } from 'react';
import { HashRouter, Route, Routes } from 'react-router-dom';
import { AppLayout } from '@/components/layout/AppLayout';
import { useApp } from '@/stores/appStore';
import { Spinner } from '@/components/common/ui';
import { useLanguage } from '@/i18n';
import { Dashboard } from '@/pages/dashboard/Dashboard';
import { ProjectsPage } from '@/pages/projects/ProjectsPage';
import { ProjectDetail } from '@/pages/projects/ProjectDetail';
import { RequestsPage } from '@/pages/pull-requests/RequestsPage';
import { RequestDetail } from '@/pages/pull-requests/RequestDetail';
import { ReviewHistory } from '@/pages/reviews/ReviewHistory';
import { ReviewWorkspace } from '@/pages/reviews/ReviewWorkspace';
import { AutomationCenter } from '@/pages/automation/AutomationCenter';
import { AiManagement } from '@/pages/ai-management/AiManagement';
import { PromptsPage } from '@/pages/prompts/PromptsPage';
import { LocalRepos } from '@/pages/projects/LocalRepos';
import { SettingsPage } from '@/pages/settings/SettingsPage';

export function App() {
  const { bootstrap, loaded } = useApp();
  const lang = useLanguage();
  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);
  useEffect(() => {
    bootstrap();
  }, [bootstrap]);
  if (!loaded) {
    return (
      <div className="grid h-full place-items-center">
        <div className="flex items-center gap-3 text-dim">
          <img src="/logo.svg" alt="" className="size-8" />
          <Spinner />
        </div>
      </div>
    );
  }
  return (
    // Keyed by language: switching language re-renders every screen with the new dictionary.
    <HashRouter key={lang}>
      <Routes>
        <Route element={<AppLayout />}>
          <Route index element={<Dashboard />} />
          <Route path="projects" element={<ProjectsPage />} />
          <Route path="projects/:id" element={<ProjectDetail />} />
          <Route path="local" element={<LocalRepos />} />
          <Route path="requests" element={<RequestsPage />} />
          <Route path="requests/:projectId/:number" element={<RequestDetail />} />
          <Route path="reviews" element={<ReviewHistory />} />
          <Route path="reviews/:id" element={<ReviewWorkspace />} />
          <Route path="automation" element={<AutomationCenter />} />
          <Route path="ai" element={<AiManagement />} />
          <Route path="prompts" element={<PromptsPage />} />
          <Route path="settings" element={<SettingsPage />} />
        </Route>
      </Routes>
    </HashRouter>
  );
}
