use super::*;

struct Fixture {
    list: Value,
    detail: Value,
}
impl Api for Fixture {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "Stack reading must not write");
        match endpoint {
            "repos/example/demo/stacks?pull_request=42&per_page=2" => Ok(self.list.clone()),
            "repos/example/demo/stacks/47" => Ok(self.detail.clone()),
            _ => bail!("Unexpected endpoint: {endpoint}"),
        }
    }
}
fn detail() -> Value {
    json!({"number":47,"base":{"ref":"main","sha":null},"pull_requests":[
        {"number":50,"title":"First","html_url":"https://github.com/example/demo/pull/50","state":"closed","draft":false,"merged_at":"2026-01-01T00:00:00Z","head":{"ref":"first"}},
        {"number":42,"title":"Current","html_url":"https://github.com/example/demo/pull/42","state":"open","draft":false,"merged_at":null,"head":{"ref":"second"}},
        {"number":41,"title":"Draft","html_url":"https://github.com/example/demo/pull/41","state":"open","draft":true,"merged_at":null,"head":{"ref":"third"}},
        {"number":44,"title":"Closed","html_url":"https://github.com/example/demo/pull/44","state":"closed","draft":false,"merged_at":null,"head":{"ref":"last"}}
    ]})
}
#[test]
fn native_membership_uses_two_fixed_reads_preserves_order_and_status() {
    let github = GitHub::with_api(
        "example/demo".parse().unwrap(),
        Fixture {
            list: json!([{"number":47}]),
            detail: detail(),
        },
    );
    let stack = github.pull_request_stack(42).unwrap().unwrap();
    assert_eq!(
        stack.members.iter().map(|m| m.number).collect::<Vec<_>>(),
        [50, 42, 41, 44]
    );
    assert_eq!(
        stack.members.iter().map(|m| m.state).collect::<Vec<_>>(),
        [
            PrState::Merged,
            PrState::Open,
            PrState::Draft,
            PrState::Closed
        ]
    );
    assert_eq!(stack.base, "main");
}
#[test]
fn empty_and_invalid_membership_are_not_conflated() {
    let github = GitHub::with_api(
        "example/demo".parse().unwrap(),
        Fixture {
            list: json!([]),
            detail: Value::Null,
        },
    );
    assert!(github.pull_request_stack(42).unwrap().is_none());
    for mutate in 0..5 {
        let mut detail = detail();
        match mutate {
            0 => detail["number"] = json!(99),
            1 => detail["pull_requests"][1]["number"] = json!(50),
            2 => {
                detail["pull_requests"][1]["html_url"] =
                    json!("https://github.com/other/repo/pull/42")
            }
            3 => {
                detail["pull_requests"].as_array_mut().unwrap().remove(1);
            }
            _ => detail["pull_requests"][0]["title"] = Value::Null,
        };
        let github = GitHub::with_api(
            "example/demo".parse().unwrap(),
            Fixture {
                list: json!([{"number":47}]),
                detail,
            },
        );
        assert!(github.pull_request_stack(42).is_err(), "{mutate}");
    }
    let github = GitHub::with_api(
        "example/demo".parse().unwrap(),
        Fixture {
            list: json!([{"number":47},{"number":48}]),
            detail: detail(),
        },
    );
    assert!(github.pull_request_stack(42).is_err());
}
