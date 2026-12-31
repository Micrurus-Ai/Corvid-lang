//! Browser modules used by Corvid live views, written once from a program's
//! `live` declarations for `corvid serve` and for a server `corvid build
//! --target=server` makes. The SDK modules are TypeScript compiler output,
//! held to it by scripts/verify_client_package.py, which CI runs.
use corvid_abi::app_contract::ContractLive;
use std::borrow::Cow;

/// Each module's name, media type and bytes; none for a program without a
/// `live` declaration.
pub fn for_contract(
    live: &[ContractLive],
) -> serde_json::Result<Vec<(&'static str, &'static str, Cow<'static, [u8]>)>> {
    let mut assets = Vec::new();
    if live.is_empty() {
        return Ok(assets);
    }
    let mime = "text/javascript; charset=utf-8";
    macro_rules! sdk_module {
        ($name:literal) => {
            assets.push((
                $name,
                mime,
                Cow::Borrowed(&include_bytes!(concat!(
                    "../../../sdk/typescript/client/browser/",
                    $name
                ))[..]),
            ))
        };
    }
    sdk_module!("errors.js");
    sdk_module!("live-rows.js");
    sdk_module!("path.js");
    sdk_module!("live-connection.js");
    let mut module = String::from(include_str!(
        "../../corvid-codegen-wasm/src/row_order.js"
    ));
    module.push_str(include_str!("live-element.js"));
    module.push_str("\nconst liveDeclarations = new Map(");
    module.push_str(&serde_json::to_string(live)?);
    module.push_str(".map(route => [JSON.stringify([route.server, route.name]), route]));\n");
    module.push_str("customElements.define('corvid-live', CorvidLiveList);\n");
    assets.push(("live-element.js", mime, Cow::Owned(module.into_bytes())));
    Ok(assets)
}
