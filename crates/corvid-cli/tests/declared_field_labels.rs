mod serve_support;

use std::process::{Child, Command};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const EXPENSES: &str = r#"type Expense:
    value_eur: Int shown as "Value (€)" where between(1, 2000)
    note: String shown as "What <for> & why"
    paid_by: String

action save(expense: Expense) -> Int requires anyone:
    return expense.value_eur

traces: none

server expenses:
    route GET "/" -> html:
        return form_for(save, "Save")

    route POST "/expenses" form Expense -> html:
        return body.note

    route GET "/edit" -> html:
        return form_for(save, Expense(4, "Fare", "Ana"), "Edit")
"#;

#[test]
fn field_labels_survive_formatting_and_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, EXPENSES).unwrap();
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_corvid"));
        cmd.current_dir(dir.path())
            .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
        cmd
    };
    for args in [
        &["fmt", "main.cor"][..],
        &["build", "main.cor", "--target=server"],
    ] {
        let out = cli().args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains(r#"shown as "Value (€)" where between"#));
    let binary = dir
        .path()
        .join("target/server/main_server")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let mut serve = cli();
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]);
    let mut built = Command::new(binary);
    built.current_dir(dir.path()).env("CORVID_PORT", "0");
    let answers = [&mut serve, &mut built].map(|cmd| {
        let (child, port) = serve_support::serve_on_its_own_port(cmd);
        let _server = Server(child);
        let browser = [("Accept".to_string(), "text/html".to_string())];
        let pages = [
            ("GET", "/", "", 200),
            ("GET", "/edit", "", 200),
            (
                "POST",
                "/actions/save",
                "value_eur=0&note=Fare&paid_by=Ana",
                400,
            ),
        ]
        .map(|(method, url, body, expected)| {
            let (status, _, page) = serve_support::request_as(
                port,
                method,
                url,
                "application/x-www-form-urlencoded",
                body,
                &browser,
            )
            .unwrap();
            assert_eq!(status, expected, "{url}");
            let html = page.as_str().unwrap();
            for text in [
                "<label>Value (€)<",
                "<label>What &lt;for&gt; &amp; why<",
                "<label>Paid by<",
                r#"name="value_eur""#,
            ] {
                assert!(html.contains(text), "{url} missing {text}");
            }
            if status == 400 {
                assert!(html.contains("Value (€): Write a number between 1 and 2000."));
            }
            page
        });
        let (status, _, refusal) = serve_support::request_as(
            port,
            "POST",
            "/expenses",
            "application/x-www-form-urlencoded",
            "value_eur=0&note=Fare&paid_by=Ana",
            &browser,
        )
        .unwrap();
        assert_eq!(status, 400);
        assert!(refusal
            .as_str()
            .unwrap()
            .contains("Value (€): Write a number between 1 and 2000."));
        let (status, _, value) = serve_support::request(
            port,
            "POST",
            "/actions/save",
            r#"{"value_eur":5,"note":"Fare","paid_by":"Ana"}"#,
            &[],
        )
        .unwrap();
        assert_eq!((status, value), (200, serde_json::json!(5)));
        (pages, refusal)
    });
    assert_eq!(answers[0], answers[1]);
}
