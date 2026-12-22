//! Resolve page subscription paths against the compiled live declarations.
use crate::serve_cmd::bind_path;
use corvid_ast::RouteResponseKind;
use corvid_driver::Value;
use corvid_ir::{IrFile, IrRoute};
use corvid_runtime::route_path;

/// Each live route's declared path, with its server and its place there.
pub(in crate::serve_cmd) struct Routes(Vec<(String, usize, usize)>);

impl Routes {
    pub(in crate::serve_cmd) fn new(ir: &IrFile) -> anyhow::Result<Self> {
        let mut routes = Vec::new();
        for (server_index, server) in ir.servers.iter().enumerate() {
            for (route_index, route) in server.routes.iter().enumerate() {
                if route.response_kind == RouteResponseKind::Live {
                    routes.push((route.path.clone(), server_index, route_index));
                }
            }
        }
        Ok(Self(routes))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The live route `path` reaches, by the rule every route is reached
    /// by (`corvid_runtime::route_path`), and its typed path argument.
    pub(super) fn resolve<'a>(&self, ir: &'a IrFile, path: &str) -> Option<(&'a IrRoute, Value)> {
        let (named, server, index) = self
            .0
            .iter()
            .filter_map(|(pattern, server, index)| route_path::reaches(pattern, path).map(|named| (pattern, named, *server, *index)))
            .reduce(|best, next| if route_path::outranks(next.0, best.0) { next } else { best })
            .map(|(_, named, server, index)| (named, server, index))?;
        let route = &ir.servers[server].routes[index];
        let types_by_id = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        let argument = bind_path(&route.path_params, &types_by_id, |name| {
            named.iter().find(|(given, _)| given == name).map(|(_, value)| value.clone().into())
        })
        .ok()?;
        Some((route, argument))
    }
}
