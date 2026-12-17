//! Test-only fake AI CLI used by the CLI process integration tests.
//! Usage: diffmind-mock-cli <mode> [model]
//!   review  – reads stdin, prints a valid DiffMind JSON report referencing the first <file path>
//!   wrapped – like review but wrapped in {"result": "..."} (Claude-style JSON envelope)
//!   garbage – prints non-JSON text
//!   sleep   – sleeps 60 s (for timeout/cancel tests)
//!   env     – prints the environment variable names it can see
//!   fail    – writes to stderr and exits 3

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("review");
    let mut input = String::new();
    if mode != "sleep" && mode != "env" {
        let _ = std::io::stdin().read_to_string(&mut input);
    }
    let path = input
        .split("<file path=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap_or("unknown.txt")
        .to_string();
    // First added line number in the compact numbered diff ("<n>+content").
    let line = input
        .lines()
        .find_map(|l| {
            let digits: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && l[digits.len()..].starts_with('+') {
                digits.parse::<u32>().ok()
            } else {
                None
            }
        })
        .unwrap_or(1);
    let report = format!(
        r#"{{"summary":"Mock review found one issue.","overallRisk":"medium","reviewedFiles":1,"unreviewedFiles":[],"findings":[{{"id":"finding-001","severity":"high","category":"bug","title":"Mock defect","description":"Mock description","filePath":"{path}","line":{{"side":"new","start":{line},"end":{line}}},"confidence":0.9,"evidence":"","impact":"Mock impact","recommendation":"Mock fix","actionable":true}}],"generalRecommendations":[],"testSuggestions":[],"limitations":[]}}"#
    );
    match mode {
        "review" => println!("{report}"),
        "wrapped" => println!("{}", serde_json::json!({ "type": "result", "is_error": false, "result": report })),
        "garbage" => println!("I think the code looks fine overall!"),
        "sleep" => std::thread::sleep(std::time::Duration::from_secs(60)),
        "env" => {
            let names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
            println!("{}", names.join("\n"));
        }
        "fail" => {
            eprintln!("mock failure: something broke");
            std::process::exit(3);
        }
        _ => println!("{report}"),
    }
}
