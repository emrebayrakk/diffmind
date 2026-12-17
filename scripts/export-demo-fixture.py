"""Export a demo fixture from the local DiffMind database for screenshots (`npm run dev` + `?demo`).

Usage: python scripts/export-demo-fixture.py
No secrets are stored in the database; machine-specific paths are replaced.
"""
import json
import os
import sqlite3

DB = os.path.join(os.environ["APPDATA"], "com.diffmind.desktop", "diffmind.db")
OUT = os.path.join(os.path.dirname(__file__), "..", "src", "demo", "fixture.json")

c = sqlite3.connect(DB)
c.row_factory = sqlite3.Row
J = lambda s, d=None: json.loads(s) if s else d


def rows(sql, *a):
    return [dict(r) for r in c.execute(sql, a)]


projects = [
    {
        "id": p["id"], "platform": p["platform"], "connectionId": p["connection_id"], "remoteId": p["remote_id"], "name": p["name"],
        "namespace": p["namespace"], "defaultBranch": p["default_branch"], "webUrl": p["web_url"], "description": p["description"],
        "languages": J(p["languages_json"], []), "visibility": p["visibility"], "favorite": bool(p["favorite"]), "localPath": None,
        "createdAt": p["created_at"], "lastSyncedAt": p["last_synced_at"],
    }
    for p in rows("select * from projects")
]
connections = [
    {"id": r["id"], "platform": r["platform"], "name": r["name"], "baseUrl": r["base_url"], "username": r["username"], "status": r["status"],
     "hasCredential": True, "createdAt": r["created_at"], "updatedAt": r["updated_at"]}
    for r in rows("select * from connections")
]
providers = []
for r in rows("select * from ai_providers"):
    opts = J(r["options_json"], {})
    if opts.get("executablePath"):
        opts["executablePath"] = "claude"
    providers.append({"id": r["id"], "name": r["name"], "kind": r["kind"], "endpoint": r["endpoint"], "model": r["model"], "options": opts,
                      "enabled": bool(r["enabled"]), "isDefault": True, "hasCredential": False, "locality": "remote",
                      "createdAt": r["created_at"], "updatedAt": r["updated_at"]})

execs = []
for e in rows("select * from review_executions"):
    files = [{"path": f["path"], "analyzed": bool(f["analyzed"]), "excluded": (f["reason"] or "").startswith("excluded"), "reason": f["reason"],
              "additions": f["additions"], "deletions": f["deletions"]} for f in rows("select * from review_files where execution_id=?", e["id"])]
    findings = [{
        "id": f["id"], "executionId": f["execution_id"], "externalId": f["external_id"], "severity": f["severity"], "category": f["category"],
        "title": f["title"], "description": f["description"], "filePath": f["file_path"], "side": f["side"], "startLine": f["start_line"],
        "endLine": f["end_line"], "evidence": f["evidence"], "evidenceVerified": bool(f["evidence_verified"]), "impact": f["impact"],
        "recommendation": f["recommendation"], "confidence": f["confidence"], "actionable": bool(f["actionable"]), "status": f["status"],
        "mapping": J(f["mapping_json"]), "unmappedReason": f["unmapped_reason"], "sources": J(f["sources_json"], []), "commentBody": f["comment_body"],
        "fingerprint": f["fingerprint"], "carriedOver": bool(f["carried_over"]), "createdAt": f["created_at"], "updatedAt": f["updated_at"],
    } for f in rows("select * from findings where execution_id=?", e["id"])]
    published = [{"id": p["id"], "executionId": p["execution_id"], "findingId": p["finding_id"], "kind": p["kind"], "remoteId": p["remote_id"],
                  "url": p["url"], "status": p["status"], "error": p["error"], "automatic": bool(p["automatic"]), "headSha": p["head_sha"],
                  "createdAt": p["created_at"]} for p in rows("select * from published_comments where execution_id=?", e["id"])]
    execs.append({
        "execution": {
            "id": e["id"], "jobId": e["job_id"], "projectId": e["project_id"], "projectName": next((p["name"] for p in projects if p["id"] == e["project_id"]), None),
            "requestNumber": e["request_number"], "requestTitle": e["request_title"], "source": e["source"], "providerIds": J(e["provider_ids_json"], []),
            "models": J(e["models_json"], []), "promptId": e["prompt_id"], "promptVersion": e["prompt_version"], "profileId": e["profile_id"],
            "status": e["status"], "summary": e["summary"], "overallRisk": e["overall_risk"], "headSha": e["head_sha"], "baseSha": e["base_sha"],
            "startSha": e["start_sha"], "files": files, "limitations": J(e["limitations_json"], []), "generalRecommendations": J(e["recommendations_json"], []),
            "testSuggestions": J(e["test_suggestions_json"], []), "agentReports": J(e["agent_reports_json"], []), "error": e["error"],
            "startedAt": e["started_at"], "completedAt": e["completed_at"], "findingCount": len(findings),
        },
        "findings": findings,
        "diff": J(e["diff_cache_json"]),
        "published": published,
    })

requests = [{"id": r["id"], "projectId": r["project_id"], "request": J(r["data_json"]), "syncedAt": r["synced_at"],
             "lastReviewStatus": "completed", "lastReviewedSha": r["head_sha"], "lastExecutionId": execs[0]["execution"]["id"] if execs else None}
            for r in rows("select * from review_requests")]
prompts = [{"id": p["id"], "name": p["name"], "description": p["description"], "content": p["content"], "languageFilters": J(p["language_filters_json"], []),
            "categories": J(p["categories_json"], []), "severityFilters": [], "enabled": bool(p["enabled"]), "isDefault": bool(p["is_default"]),
            "builtin": bool(p["builtin"]), "version": p["version"], "createdAt": p["created_at"], "updatedAt": p["updated_at"]}
           for p in rows("select * from prompts order by builtin desc, name")]
settings = json.loads(rows("select value_json from app_settings where key='app'")[0]["value_json"])
settings["automationPaused"] = False

os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, "w", encoding="utf-8") as f:
    json.dump({"settings": settings, "projects": projects, "connections": connections, "providers": providers, "executions": execs,
               "requests": requests, "prompts": prompts}, f, ensure_ascii=False, indent=1)
print("wrote", os.path.normpath(OUT), "executions:", len(execs), "findings:", sum(len(e["findings"]) for e in execs))
