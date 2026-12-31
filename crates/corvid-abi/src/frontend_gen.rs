//! React frontend scaffolding from the Application Contract
//! (slice 51q).
//!
//! `emit_react_frontend` produces a complete, runnable Vite + React +
//! TypeScript starter the developer OWNS and modifies: the generated
//! typed client (`src/corvid/`, reusing slice 51l), a configured
//! `CorvidClient`, and an `App.tsx` that wires a sign-in row plus a
//! form per action using the `@corvid-lang/react` components.
//! Unlike the client/hooks/components (which are shipped and reused),
//! these files are a STARTING POINT — regenerate a fresh project, then
//! edit freely; nothing here is overwritten on a re-run you don't ask
//! for.

use crate::app_contract::{ApplicationContract, ContractAction, ContractCallable};
use crate::ts_client::{emit_ts_client, GeneratedFile};
use crate::form_input::{form_input, FormInput};
use crate::ts_names;

/// Generate the React starter project files for a contract.
pub fn emit_react_frontend(contract: &ApplicationContract) -> Result<Vec<GeneratedFile>, crate::sdk_gen::SdkRefusal> {
    let mut files = Vec::new();

    // The generated typed client goes under src/corvid/.
    for gf in emit_ts_client(contract)? {
        files.push(GeneratedFile {
            filename: format!("src/corvid/{}", gf.filename),
            contents: gf.contents,
        });
    }

    files.push(GeneratedFile { filename: "package.json".into(), contents: PACKAGE_JSON.replace("CORVID_VERSION", env!("CARGO_PKG_VERSION")) });
    files.push(GeneratedFile { filename: "tsconfig.json".into(), contents: TSCONFIG.into() });
    files.push(GeneratedFile { filename: "vite.config.ts".into(), contents: vite_config(contract) });
    files.push(GeneratedFile { filename: "index.html".into(), contents: INDEX_HTML.into() });
    files.push(GeneratedFile { filename: "src/main.tsx".into(), contents: MAIN_TSX.into() });
    files.push(GeneratedFile { filename: "src/client.ts".into(), contents: CLIENT_TS.into() });
    files.push(GeneratedFile {
        filename: "src/vite-env.d.ts".into(),
        contents: "/// <reference types=\"vite/client\" />\n".into(),
    });
    files.push(GeneratedFile { filename: "src/App.tsx".into(), contents: app_tsx(contract) });
    files.push(GeneratedFile { filename: "README.md".into(), contents: README.into() });

    Ok(files)
}

fn app_tsx(contract: &ApplicationContract) -> String {
    let providers = contract
        .identities
        .iter()
        .flat_map(|i| i.providers.iter().map(|p| format!("\"{}\"", p.name)))
        .collect::<Vec<_>>()
        .join(", ");

    let mut sections = String::new();
    for action in &contract.actions {
        sections.push_str(&action_section(action, contract));
    }
    if contract.actions.is_empty() {
        sections.push_str("      <p>No actions in this contract yet. Declare an `action` to give this page something to call.</p>\n");
    }

    let signin = if providers.is_empty() {
        String::new()
    } else {
        format!("      <CorvidSignIn client={{client}} providers={{[{providers}]}} />\n")
    };

    format!(
        "// Starter page — you own this file; edit freely.\n\
import {{ CorvidAgentForm, CorvidRouteStreamForm, CorvidSignIn }} from \"@corvid-lang/react\";\n\
import {{ client, api }} from \"./client\";\n\n\
export default function App() {{\n  \
return (\n    \
<main style={{{{ maxWidth: 720, margin: \"2rem auto\", fontFamily: \"system-ui\" }}}}>\n      \
<h1>Corvid app</h1>\n\
{signin}{sections}    </main>\n  );\n}}\n"
    )
}

/// A form for one action. Its fields are the record's fields when the
/// action takes one record, otherwise its parameters; the call goes
/// through the generated `api` method, so a changed input fails to
/// compile here.
fn action_section(action: &ContractAction, contract: &ApplicationContract) -> String {
    let c: &ContractCallable = &action.callable;
    let name = &c.name;
    let form = if c.capabilities.streaming { "CorvidRouteStreamForm" } else { "CorvidAgentForm" };
    let record = action
        .input_type
        .as_ref()
        .and_then(|ty| contract.types.iter().find(|t| &t.name == ty));
    let inputs: Option<Vec<(String, FormInput)>> = match record {
        Some(record) => record.fields.iter().map(|f| Some((f.key().to_string(), form_input(f.key(), &f.type_name, f.label.as_deref(), &f.bounds, contract)?))).collect(),
        None => c.inputs.iter().map(|p| Some((p.name.clone(), form_input(&p.name, &p.type_name, None, &p.bounds, contract)?))).collect(),
    };
    let Some(inputs) = inputs else {
        return format!(
            "      <section>\n        <h2>{name}</h2>\n        <p>This action takes a file, which the generated client cannot send to an action yet.</p>\n      </section>\n"
        );
    };
    let fields: Vec<&str> = inputs.iter().map(|(_, input)| input.field.as_str()).collect();
    let call = match record {
        Some(_) => {
            let value: Vec<String> = inputs.iter().map(|(key, input)| format!("{}: {}", ts_names::property(key), input.value)).collect();
            format!("{{ {} }}", value.join(", "))
        }
        None => inputs.iter().map(|(_, input)| input.value.as_str()).collect::<Vec<_>>().join(", "),
    };
    format!(
        "      <section>\n        <h2>{name}</h2>\n        <{form} fields={{[{fields}]}} call={{(v) => api.{method}({call})}} submitLabel=\"Run {name}\" />\n      </section>\n",
        fields = fields.join(", "),
        method = ts_names::action_method(contract, name),
    )
}

/// `CORVID_VERSION` is this Corvid's own version, which a release publishes
/// both of Corvid's packages at.
const PACKAGE_JSON: &str = r#"{
  "name": "corvid-frontend",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc && vite build",
    "typecheck": "tsc --noEmit"
  },
  "dependencies": {
    "@corvid-lang/client": "CORVID_VERSION",
    "@corvid-lang/react": "CORVID_VERSION",
    "react": "19.3.1",
    "react-dom": "19.3.1"
  },
  "devDependencies": {
    "@types/react": "19.3.4",
    "@types/react-dom": "19.3.0",
    "@vitejs/plugin-react": "4.3.0",
    "typescript": "5.9.3",
    "vite": "5.4.0"
  }
}
"#;

const TSCONFIG: &str = r#"{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2022", "DOM", "DOM.AsyncIterable"],
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "skipLibCheck": true,
    "noEmit": true
  },
  "include": ["src"]
}
"#;

/// The page and the Corvid server must share an address: a browser lets no
/// page call a server at another one, unless that server allows it. So the
/// development server passes on the paths that Corvid answers.
const VITE_CONFIG: &str = r#"import { defineConfig, loadEnv } from "vite";
import react from "@vitejs/plugin-react";

// What the Corvid server answers: each of these and what lies under it, so
// `/stock` and `/stock/7` but not a page of your own at `/stockroom`. Add a
// new route's first part here.
const corvid = [PATHS];

// The paths as Vite reads them: `^` begins a pattern, and `/__` begins every
// path of Corvid's own, such as `/__approvals`.
const passedOn = ["^/__", ...corvid.map((path) => `^${path.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:[/?]|$)`)];

// `npm run dev` passes these on to your running `corvid serve`, so that the
// browser sees one address. Set VITE_CORVID_BACKEND to name another server.
export default defineConfig(({ mode }) => {
  const backend = loadEnv(mode, ".").VITE_CORVID_BACKEND ?? "http://localhost:8080";
  return {
    plugins: [react()],
    server: { proxy: Object.fromEntries(passedOn.map((path) => [path, backend])) },
  };
});
"#;

fn vite_config(contract: &ApplicationContract) -> String {
    let mut paths = vec!["/actions".to_string(), "/auth".to_string()];
    for route in &contract.routes {
        let first = route.path.trim_start_matches('/').split('/').next().unwrap_or_default();
        let path = format!("/{first}");
        if !first.is_empty() && !first.starts_with('{') && !paths.contains(&path) {
            paths.push(path);
        }
    }
    VITE_CONFIG.replace("PATHS", &paths.iter().map(|path| ts_names::quote(path)).collect::<Vec<_>>().join(", "))
}

const INDEX_HTML: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>Corvid app</title>
    <style>
      body { margin: 0; padding: 0 1rem; }
      input, select, textarea, button { font: inherit; max-width: 100%; }
      :focus-visible { outline: 3px solid #1a5fb4; outline-offset: 2px; }
    </style>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
"#;

const MAIN_TSX: &str = r#"import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App.js";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
"#;

const CLIENT_TS: &str = r#"import { CorvidClient } from "@corvid-lang/client";
import { Api } from "./corvid/api.js";

// The page calls the address it came from. `npm run dev` passes the calls on
// to `corvid serve` (vite.config.ts); where you host the app, put the built
// page and the Corvid server behind one address.
export const client = new CorvidClient({ baseUrl: "" });
export const api = new Api(client);
"#;

const README: &str = r#"# Corvid frontend starter

Generated by `corvid generate frontend --framework react`. You own these
files — edit them freely. Install the two preview packages from your Corvid
source checkout. Replace the paths below with the paths to that checkout.
The first two lines build the packages, the client first.

```bash
(cd /path/to/Corvid-lang/sdk/typescript/client && npm ci && npm run build)
(cd /path/to/Corvid-lang/sdk/typescript/react && npm ci && npm run build)
npm install --install-links /path/to/Corvid-lang/sdk/typescript/client /path/to/Corvid-lang/sdk/typescript/react
npm run dev
```

Start your app with `corvid serve` first. `npm run dev` passes the page's calls
on to it, at `http://localhost:8080` unless `VITE_CORVID_BACKEND` names another
address. A browser does not let a page call a server at another address, so
host the built page and the Corvid server behind one address too.

- `src/corvid/` — the generated typed client (`types.ts` + `api.ts`).
  Regenerate with `corvid generate frontend` (or `corvid contract
  ts-client`) whenever the Corvid source changes.
- `src/client.ts` — the configured `CorvidClient` + `Api`.
- `src/App.tsx` — a starter page with a form per action and a
  sign-in row. Replace it with your product UI; the hooks
  (`@corvid-lang/react`) are the real building blocks.
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_contract::{effect_decls_of, emit_application_contract, ContractOptions};
    use corvid_types::effects::EffectRegistry;

    fn contract_for(src: &str) -> ApplicationContract {
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
        let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
        emit_application_contract(
            &file,
            &resolved,
            &checked,
            &registry,
            &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
        )
    }

    #[test]
    fn scaffold_emits_a_runnable_project_tree() {
        let files = emit_react_frontend(&contract_for(
            "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")

public type Card:
    title: String
    points: Int

action classify(question: String) -> String requires authenticated:
    return question

action add_card(card: Card) -> Card requires authenticated:
    return card

action watch(topic: String) -> Stream<String> requires authenticated:
    yield topic

public agent helper(x: Int) -> Int:
    return x
",
        )).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.filename.as_str()).collect();
        for required in [
            "package.json",
            "tsconfig.json",
            "vite.config.ts",
            "index.html",
            "src/main.tsx",
            "src/client.ts",
            "src/App.tsx",
            "src/corvid/types.ts",
            "src/corvid/api.ts",
        ] {
            assert!(names.contains(&required), "missing {required}");
        }
        let app = &files.iter().find(|f| f.filename == "src/App.tsx").unwrap().contents;
        // Sign-in from the identity providers.
        assert!(app.contains("CorvidSignIn client={client} providers={[\"google\"]}"));
        // A form per action: its parameters, or the record it takes.
        assert!(app.contains("call={(v) => api.classify(v.question)}"), "{app}");
        assert!(app.contains("call={(v) => api.add_card({ title: v.title, points: Number(v.points) })}"), "{app}");
        assert!(app.contains("<CorvidRouteStreamForm fields={[{ name: \"topic\" }]} call={(v) => api.watch(v.topic)}"), "{app}");
        // A public agent is not callable from a page.
        assert!(!app.contains("helper"), "{app}");

        // Generated applications are reproducible inputs: direct
        // dependencies are exact versions, never moving `*`/caret ranges.
        let package = &files
            .iter()
            .find(|f| f.filename == "package.json")
            .unwrap()
            .contents;
        // A release publishes Corvid's own packages at its own version.
        for name in ["client", "react"] {
            let line = format!("\"@corvid-lang/{name}\": \"{}\"", env!("CARGO_PKG_VERSION"));
            assert!(package.contains(&line), "{package}");
        }
        assert!(README.contains("sdk/typescript/client && npm ci && npm run build"), "the client is installed built");
        assert!(README.contains("sdk/typescript/react && npm ci && npm run build"), "the hooks are installed built");
        assert!(package.contains("\"typescript\": \"5.9.3\""));
        assert!(!package.contains("\": \"*\""));
        assert!(!package.contains("\": \"^"));
    }

    #[test]
    fn a_field_whose_key_is_no_name_is_read_and_sent_by_its_key() {
        let contract = contract_for(
            "public type Signup:\n    @json(key: \"first-visit\")\n    visits: Int\n\naction client(new: Signup) -> Int requires anyone:\n    return new.visits\n",
        );
        let app = app_tsx(&contract);
        assert!(app.contains(r#"required: true }]} call={(v) => api.client_({ "first-visit": Number(v["first-visit"]) })}"#), "{app}");
    }

    /// A browser lets no page call a server at another address, so the
    /// page calls its own, and what Corvid answers is passed on.
    #[test]
    fn the_development_server_passes_on_what_corvid_answers() {
        let contract = contract_for(
            "traces: none\n\nserver shop:\n    route GET \"/stock\" -> json Int:\n        return 1\n    route GET \"/stock/{id: Int}\" -> json Int:\n        return path.id\n    route GET \"/{name}\" -> json String:\n        return path.name\n",
        );
        let files = emit_react_frontend(&contract).unwrap();
        let file = |name: &str| &files.iter().find(|file| file.filename == name).unwrap().contents;
        assert!(file("vite.config.ts").contains(r#"const corvid = ["/actions", "/auth", "/stock"];"#), "{}", file("vite.config.ts"));
        assert!(file("src/client.ts").contains(r#"new CorvidClient({ baseUrl: "" })"#), "{}", file("src/client.ts"));
    }

    /// A rule reaches its box from a record's field and from a parameter.
    #[test]
    fn a_box_holds_the_rule_its_field_or_parameter_declares() {
        let contract = contract_for(
            "public type Booking:\n    seats: Int where between(1, 9)\n\naction book(new: Booking) -> Int requires anyone:\n    return new.seats\n\naction find(near: String where len_between(2, 5)) -> String requires anyone:\n    return near\n",
        );
        let app = app_tsx(&contract);
        assert!(app.contains(r#"name: "seats", type: "number", min: 1, max: 9, refused: "Write a number between 1 and 9.""#), "{app}");
        assert!(app.contains(r#"name: "near", pattern: "[\\s\\S]{2,5}", refused: "Write text of 2 to 5 characters.", required: true"#), "{app}");
    }

    #[test]
    fn numeric_fields_are_coerced() {
        let files = emit_react_frontend(&contract_for(
            "action score(n: Int) -> Int requires anyone:
    return n
",
        )).unwrap();
        let app = &files.iter().find(|f| f.filename == "src/App.tsx").unwrap().contents;
        assert!(app.contains("api.score(Number(v.n))"));
    }
}
