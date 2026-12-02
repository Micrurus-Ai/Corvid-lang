//! A connector's secret names are read the same way before and after
//! lowering: the checker validates `ConnectorAuth::secret_names` and
//! startup asks the store for `IrConnectorAuth::secret_names`. Two copies
//! of that rule used to drift; this holds them equal for every auth form.

use corvid_driver::{compile_to_ir, connector_secret_names};

fn connector(name: &str, auth: &str) -> String {
    format!(
        "connector {name}:\n    timeout: 10s\n    redirects: same_host\n    published: yes\n    \
         base_url: \"https://api.example.com\"\n    auth: {auth}\n    modes: [mock]\n    \
         operation ping_{name}() -> String uses http_read:\n        GET \"/ping\"\n        mock: \"pong\"\n\n"
    )
}

#[test]
fn every_auth_form_names_the_same_secrets_before_and_after_lowering() {
    let src = format!(
        "effect http_read:\n    cost: 1.0\n\n{}{}{}",
        connector("bearer_api", "bearer(secret(\"API_TOKEN\"))"),
        connector("header_api", "header(\"X-Api-Key\", secret(\"API_KEY\"))"),
        connector("basic_api", "basic(secret(\"API_USER\"), secret(\"API_PASS\"))"),
    );
    let tokens = corvid_syntax::lex(&src).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "{errors:?}");
    let ir = compile_to_ir(&src).unwrap_or_else(|errors| panic!("{errors:#?}"));

    let expected = [("bearer_api", vec!["API_TOKEN"]), ("header_api", vec!["API_KEY"]), ("basic_api", vec!["API_USER", "API_PASS"])];
    for (name, names) in expected {
        let declared = file
            .decls
            .iter()
            .find_map(|decl| match decl {
                corvid_ast::Decl::Connector(c) if c.name.name == name => c.auth.as_ref(),
                _ => None,
            })
            .expect("the declared auth");
        let lowered = ir.connectors.iter().find(|c| c.name == name).expect("the lowered connector");
        assert_eq!(declared.secret_names(), names, "{name} as declared");
        assert_eq!(connector_secret_names(lowered), names, "{name} after lowering");
    }
}
