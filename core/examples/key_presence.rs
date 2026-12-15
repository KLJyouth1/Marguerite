//! Temporary capability probe: report whether the app's BYOK resolver can see
//! a Seedance key. Never prints the key itself.
fn main() {
    let r = marguerite_core::model::byok::resolve_api_key_checked(
        "seedance-ark",
        "volcengine",
        "https://ark.cn-beijing.volces.com/api/v3",
        "",
        "ARK_API_KEY",
        None,
    );
    println!(
        "configured={} source={} issue={:?}",
        !r.key.is_empty(),
        if r.key.is_empty() {
            "none"
        } else {
            r.source.as_str()
        },
        r.issue.as_ref().map(|i| format!("{i:?}"))
    );
}
