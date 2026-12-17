//! Built-in prompt library, seeded into the database on startup (idempotent).

use crate::database::prompts::{self, PromptInput};
use crate::database::Db;
use crate::Result;

pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub languages: &'static [&'static str],
    pub categories: &'static [&'static str],
    pub content: &'static str,
}

pub const TEMPLATES: &[Template] = &[
    Template {
        id: "builtin-general",
        name: "General Code Review",
        description: "Balanced review for any language: correctness, security, reliability.",
        languages: &[],
        categories: &["bug", "security", "reliability", "performance"],
        content: "Review {{PROJECT_NAME}} changes for correctness, security and reliability. Concentrate on defects a reviewer would block a merge for. Consider how the change interacts with the surrounding code shown in the context.",
    },
    Template {
        id: "builtin-dotnet",
        name: ".NET Backend Review",
        description: "C#/.NET services: async, DI lifetimes, disposal, exceptions, EF Core.",
        languages: &["csharp"],
        categories: &["bug", "security", "reliability", "database", "performance"],
        content: "This is a .NET backend. Pay special attention to: async/await misuse (async void, .Result/.Wait() deadlocks, missing ConfigureAwait where relevant, un-awaited tasks), IDisposable/IAsyncDisposable handling, DI lifetime mismatches (scoped services captured by singletons), exception handling that swallows errors, nullable reference warnings that hide real null risks, thread-safety of static state, and correct CancellationToken propagation.",
    },
    Template {
        id: "builtin-aspnet",
        name: "ASP.NET Core Review",
        description: "Controllers, minimal APIs, middleware, auth policies, model validation.",
        languages: &["csharp"],
        categories: &["security", "bug", "reliability"],
        content: "This is an ASP.NET Core application. Check authorization attributes/policies on new endpoints, model validation and over-posting, anti-forgery for cookie-authenticated state changes, CORS configuration, error responses leaking internals, correct HTTP status codes and API contract changes, middleware ordering, and HttpClient usage (IHttpClientFactory, timeouts).",
    },
    Template {
        id: "builtin-efcore",
        name: "Entity Framework Review",
        description: "EF Core queries, tracking, N+1, transactions, migrations.",
        languages: &["csharp"],
        categories: &["database", "performance", "bug"],
        content: "Focus on Entity Framework Core usage: N+1 queries and missing Include/projection, client-side evaluation, unbounded queries without paging, AsNoTracking for read-only paths, raw SQL with string interpolation (FromSqlRaw vs FromSqlInterpolated), transaction boundaries, concurrency tokens, DbContext lifetime and thread-safety, and destructive or locking migrations.",
    },
    Template {
        id: "builtin-react",
        name: "React Review",
        description: "Hooks correctness, rendering, state, effects, accessibility, XSS.",
        languages: &["javascript", "jsx", "typescript", "tsx"],
        categories: &["bug", "performance", "security", "reliability"],
        content: "This is a React codebase. Check hooks rules and dependency arrays, stale closures, effects without cleanup, race conditions in async effects, unnecessary re-renders with real cost, key usage in lists, controlled/uncontrolled input bugs, dangerouslySetInnerHTML and other XSS vectors, and error/loading state handling.",
    },
    Template {
        id: "builtin-javascript",
        name: "JavaScript Review",
        description: "Runtime errors, async handling, type coercion, Node.js security.",
        languages: &["javascript", "jsx"],
        categories: &["bug", "security", "reliability"],
        content: "Check JavaScript for runtime errors (undefined access, wrong this binding), unhandled promise rejections, missing await, loose equality and coercion bugs, prototype pollution, unsafe eval/Function, command injection in child_process, path traversal, and blocking synchronous I/O in request paths.",
    },
    Template {
        id: "builtin-typescript",
        name: "TypeScript Review",
        description: "Type-safety holes, unsafe casts, async errors.",
        languages: &["typescript", "tsx"],
        categories: &["bug", "reliability", "security"],
        content: "Check TypeScript changes for type-safety holes (any, unchecked casts, non-null assertions hiding real nulls), incorrect narrowing, unhandled promises, API contract drift between types and runtime data, and security issues in server code.",
    },
    Template {
        id: "builtin-sql",
        name: "SQL Review",
        description: "Query correctness, injection, indexes, locking, migrations.",
        languages: &["sql"],
        categories: &["database", "security", "performance"],
        content: "Review SQL for correctness (joins, NULL semantics, grouping), injection through dynamic SQL, missing indexes for new predicates, full scans on large tables, locking and transaction isolation problems, and migrations that are not backward compatible or would lock tables for long periods.",
    },
    Template {
        id: "builtin-api-security",
        name: "API Security Review",
        description: "OWASP API Top 10 oriented security review.",
        languages: &[],
        categories: &["security"],
        content: "Perform a security-focused review oriented on the OWASP API Security Top 10: broken object-level and function-level authorization, broken authentication, excessive data exposure, mass assignment, lack of rate limiting, injection, SSRF, security misconfiguration, and unsafe consumption of third-party APIs. Report only exploitable or clearly risky issues.",
    },
    Template {
        id: "builtin-performance",
        name: "Performance Review",
        description: "Algorithmic complexity, allocations, I/O, caching.",
        languages: &[],
        categories: &["performance", "database"],
        content: "Focus on performance problems with measurable impact: algorithmic complexity on realistic input sizes, repeated I/O or queries in loops, missing batching or caching, excessive allocations in hot paths, blocking calls in async contexts, and unbounded memory growth.",
    },
    Template {
        id: "builtin-architecture",
        name: "Architecture Review",
        description: "Layering, coupling, API design, backward compatibility.",
        languages: &[],
        categories: &["architecture", "maintainability"],
        content: "Review architectural impact: layering violations, new coupling between modules, leaking abstractions, breaking public API or contract changes, missing backward compatibility, and design choices that will make the change hard to test or evolve. Only report concrete, consequential issues.",
    },
];

pub async fn seed(db: &Db) -> Result<()> {
    for t in TEMPLATES {
        let exists = prompts::get(db, t.id).await.is_ok();
        if exists {
            continue;
        }
        prompts::create_with_id(
            db,
            t.id,
            &PromptInput {
                name: t.name.into(),
                description: Some(t.description.into()),
                content: t.content.into(),
                language_filters: t.languages.iter().map(|s| s.to_string()).collect(),
                categories: t.categories.iter().map(|s| s.to_string()).collect(),
                severity_filters: vec![],
                enabled: true,
            },
            true,
        )
        .await?;
    }
    if prompts::get_default(db).await?.is_none() {
        prompts::set_default(db, "builtin-general").await?;
    }
    Ok(())
}
