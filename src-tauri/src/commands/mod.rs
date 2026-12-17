//! IPC commands. Rules: validate input, call core services, never return secrets.

mod ai;
mod automation;
mod data;
mod hosting;
mod reviews;

use diffmind_core::AppError;

pub type CmdResult<T> = Result<T, AppError>;

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        // settings & data
        data::get_app_info,
        data::get_settings,
        data::update_settings,
        data::grant_remote_consent,
        data::revoke_remote_consent,
        data::get_statistics,
        data::list_audit_log,
        data::read_logs,
        data::export_config,
        data::import_config,
        data::clear_history,
        data::clear_source_cache,
        data::delete_all_data,
        // connections & projects & requests
        hosting::list_connections,
        hosting::create_connection,
        hosting::update_connection,
        hosting::delete_connection,
        hosting::test_connection,
        hosting::list_remote_repositories,
        hosting::list_projects,
        hosting::import_project,
        hosting::add_local_project,
        hosting::delete_project,
        hosting::set_project_favorite,
        hosting::get_project_settings,
        hosting::get_project_memory,
        hosting::refresh_project_memory,
        hosting::update_project_memory_notes,
        hosting::update_project_settings,
        hosting::refresh_requests,
        hosting::list_review_requests,
        hosting::get_review_request_detail,
        hosting::local_repo_info,
        hosting::local_diff,
        // AI providers, prompts, profiles
        ai::list_providers,
        ai::create_provider,
        ai::update_provider,
        ai::delete_provider,
        ai::test_provider,
        ai::list_provider_models,
        ai::detect_cli_agents,
        ai::list_prompts,
        ai::create_prompt,
        ai::update_prompt,
        ai::delete_prompt,
        ai::duplicate_prompt,
        ai::set_prompt_enabled,
        ai::set_default_prompt,
        ai::list_prompt_versions,
        ai::preview_prompt,
        ai::export_prompts,
        ai::import_prompts,
        ai::list_profiles,
        ai::save_profile,
        ai::delete_profile,
        // reviews
        reviews::start_review,
        reviews::start_local_review,
        reviews::cancel_review,
        reviews::list_executions,
        reviews::get_execution,
        reviews::update_finding,
        reviews::publish_findings,
        // automation
        automation::get_automation_overview,
        automation::list_jobs,
        automation::get_job,
        automation::cancel_job,
        automation::retry_job,
        automation::retry_failed_jobs,
        automation::set_job_priority,
        automation::set_automation_paused,
        automation::set_project_paused,
        automation::poll_project_now,
        automation::queue_review,
    ]
}
