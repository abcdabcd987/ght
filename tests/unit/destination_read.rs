use super::*;
use serde_json::{Value, json};

struct HeaderApi {
    url: &'static str,
}
impl Api for HeaderApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "No publication in read fixture");
        if endpoint == "repos/example/demo/pulls/42" {
            Ok(json!({
                "number":42, "title":"New destination", "body":"readable",
                "head":{"sha":"head"}, "base":{"sha":"base"},
                "html_url":self.url, "user":{"login":"author"}, "changed_files":0
            }))
        } else {
            Ok(json!([]))
        }
    }
}

#[test]
fn staged_destination_validates_qualified_identity_before_install_and_keeps_case_insensitive_repo()
{
    for (url, accepted) in [
        ("https://github.com/Example/Demo/pull/42", true),
        ("https://github.com/other/demo/pull/42", false),
        ("https://github.com/example/demo/pull/43", false),
        ("https://foreign.test/example/demo/pull/42", false),
        ("http://github.com/example/demo/pull/42", false),
        ("https://user@github.com/example/demo/pull/42", false),
        ("https://github.com/example/demo/pull/42?redirect=x", false),
        ("https://github.com/example/demo/pull/42#other", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let old = "example/old".parse().unwrap();
        let mut app = App::new(
            old,
            "demo".into(),
            false,
            DraftStore::new(root.path().into()).unwrap(),
        );
        app.receive(
            0,
            Ok(Response::Loaded(ght::demo::pull_request_at(&app.repo, 42))),
        );
        let target: Target = "https://github.com/example/demo/pull/42".parse().unwrap();
        let effect = app.open_target(target.clone()).unwrap().unwrap();
        let generation = app.begin(&effect);
        let github = GitHub::with_api(target.repo.clone(), HeaderApi { url });
        read_destination(&github, target, "github.com", |response| {
            app.receive(generation, response)
        });
        assert_eq!(
            app.repo.to_string(),
            if accepted {
                "example/demo"
            } else {
                "example/old"
            }
        );
        assert_eq!(
            app.pr.as_ref().unwrap().summary.title == "New destination",
            accepted
        );
        assert_eq!(app.navigation.epoch, u64::from(accepted));
        if !accepted {
            assert!(
                app.navigation
                    .dialog
                    .as_ref()
                    .unwrap()
                    .error
                    .as_ref()
                    .unwrap()
                    .contains("identity")
            );
        }
    }
}
