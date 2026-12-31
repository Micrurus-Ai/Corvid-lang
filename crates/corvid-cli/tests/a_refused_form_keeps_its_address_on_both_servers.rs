//! A route can read a query and a form, which a page's author writes by
//! hand (`form_for` draws a form for one or the other). When its form is refused, the form
//! comes back posting to the address it was sent to, query and all. It came
//! back posting to the path alone: a person who corrected it was then
//! refused for the query it had lost, or, where the query was optional, was
//! answered as though it had never been there.
//!
//! When the query is what was refused, no form can put it right. A built
//! server drew the form again anyway, saying that a field it does not have
//! was wrong.

mod serve_support;

use std::process::{Child, Command};

const LIBRARY: &str = r#"type Place:
    shelf: Int where between(1, 9)
    note: Option<String>

type Book:
    title: String where len_between(2, 20)

traces: none

server library:
    timeout: 30s
    page language: "en"
    route POST "/books" query Place form Book -> html:
        return body.title + " on shelf " + query.shelf.to_string() + ", " + query.note.unwrap_or("no note")
"#;

struct Served(Child, u16);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn post(server: &Served, address: &str, form: &str) -> (u16, String) {
    let asked = [("Accept".to_string(), "text/html,*/*;q=0.8".to_string()), ("Referer".to_string(), "http://localhost/".to_string())];
    let (status, _, body) = serve_support::request_as(server.1, "POST", address, "application/x-www-form-urlencoded", form, &asked).expect("the server answers");
    (status, body.as_str().map_or_else(|| body.to_string(), str::to_string))
}

/// The address the form on `page` posts to, as a browser reads it.
fn posts_to(page: &str) -> String {
    let after = page.split("action=\"").nth(1).unwrap_or_else(|| panic!("no form on the page: {page}"));
    after.split('"').next().unwrap().replace("&amp;", "&")
}

#[test]
fn a_refused_form_comes_back_with_its_query_on_both_servers() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), LIBRARY).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    for (name, mut command) in [("corvid serve", serve), ("a built server", serve_support::built_server(dir.path()))] {
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        let server = Served(child, port);

        let address = "/books?shelf=3&note=a%20%22blue%22%20%26%20old%20one";
        let (status, page) = post(&server, address, "title=x");
        assert_eq!(status, 400, "{name}: {page}");
        assert!(page.contains("<h1>Book: one thing to fix</h1>"), "{name}: {page}");
        assert_eq!(posts_to(&page), address, "{name}");
        // Corrected and sent where the form says, it is the request it was.
        let (status, answer) = post(&server, &posts_to(&page), "title=Emma");
        assert_eq!(status, 200, "{name}: {answer}");
        assert!(answer.contains("Emma on shelf 3, a \"blue\" &amp; old one") || answer.contains("Emma on shelf 3, a \"blue\" & old one"), "{name}: {answer}");

        // The query is refused: the page says so, and draws no form.
        let (status, page) = post(&server, "/books?shelf=30", "title=Emma");
        assert_eq!(status, 400, "{name}: {page}");
        assert!(!page.contains("<form"), "{name}: a form cannot put a query right: {page}");
        assert!(page.contains("between 1 and 9"), "{name}: {page}");
    }
}
