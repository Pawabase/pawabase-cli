use pawabase_cli::json;
use serde_json::json;

#[test]
fn list_reads_arrays_and_pages() {
    assert_eq!(json::list(&json!([{"name": "posts"}])).len(), 1);
    assert_eq!(json::list(&json!({"data": [{"name": "posts"}]})).len(), 1);
}

#[test]
fn encode_keeps_plain_text() {
    assert_eq!(json::encode("posts"), "posts");
    assert_eq!(json::encode("a b"), "a%20b");
}
