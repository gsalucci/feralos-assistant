//! The request the product sends for each module (`model::HttpProposer`), one JSON object per
//! line: `{"module": ..., "body": ...}`. For measurements of the model server that need the real
//! prompts (`bench/cache-cap.sh`). usage: module_requests <request text>
use assistant::model::{chat_body, step2_system, STEP2};

fn main() {
    let request = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "show it".to_string());
    let tools = assistant::catalog::builtin_tools();
    let modules: std::collections::BTreeSet<&str> =
        tools.iter().map(|t| t.module.as_str()).collect();
    for module in modules {
        let schema = toolgen::module_schema(&tools, module);
        let system = step2_system(STEP2, &tools, module);
        let body = chat_body("model", &system, &request, Some((module, &schema)));
        println!("{}", serde_json::json!({ "module": module, "body": body }));
    }
}
