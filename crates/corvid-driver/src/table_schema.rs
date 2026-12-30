//! The declared shape of a program's tables (B09), for planning
//! migrations: each table's name, key, checked column types and its
//! `renamed from` and `retired` clauses, and the engine its database runs on.

use std::collections::HashMap;
use std::path::Path;

use crate::{compile_to_ir_with_config_at_path, load_corvid_config_for, Diagnostic};
use corvid_ast::Decl;
use corvid_ir::{IrExprKind, IrFile, IrTableFilter};
use corvid_runtime::tables::{derive_indexes, QueryShape, TableColumn, TableEngine, TableSchema};
use corvid_types::table_ops::QueryCompare;

/// A `database` block as `corvid migrate` connects to it.
#[derive(Debug, Clone)]
pub struct DeclaredDatabase {
    pub name: String,
    pub engine: TableEngine,
    pub location: corvid_ast::DatabaseLocation,
    pub tables: Vec<String>,
    /// `encryption: key(secret("NAME"))`: the secret holding its data key.
    pub encryption_key_secret: Option<String>,
    /// The previous key's secret while rotating (K4).
    pub encryption_previous_secret: Option<String>,
}

/// Compile the program at `source_path` exactly as `corvid check` does:
/// imports resolve from the file's directory and its `corvid.toml`
/// applies. Returns the IR and the root module's parsed declarations.
fn compile_program(source: &str, source_path: &Path) -> Result<(corvid_ir::IrFile, corvid_ast::File), Vec<Diagnostic>> {
    let config = load_corvid_config_for(source_path);
    let ir = compile_to_ir_with_config_at_path(source, source_path, config.as_ref())?;
    let tokens = corvid_syntax::lex(source).map_err(|_| Vec::new())?;
    let (file, _) = corvid_syntax::parse_file(&tokens);
    Ok((ir, file))
}

/// The databases of the program at `source_path`: those its own module
/// declares and those its modules' tables live in, imported or not, each
/// with every table that lives in it. The program must compile, so each
/// names a running engine and a location.
pub fn declared_databases(source: &str, source_path: &Path) -> Result<Vec<DeclaredDatabase>, Vec<Diagnostic>> {
    let (_, file) = compile_program(source, source_path)?;
    let (modules, _, _) = crate::modules::resolve_module_graph(&file, source_path, &|_| None);
    let placed = placed_tables(&file, &modules);
    let mut databases: Vec<&corvid_ast::DatabaseDecl> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Database(db) => Some(db),
            _ => None,
        })
        .collect();
    for (_, database) in &placed {
        if !databases.iter().any(|known| std::ptr::eq(*known, *database)) {
            databases.push(database);
        }
    }
    Ok(databases
        .into_iter()
        .filter_map(|db| {
            Some(DeclaredDatabase {
                name: db.name.name.clone(),
                engine: TableEngine::from_declaration(&db.engine.as_ref()?.name, db.tls.as_ref().map(|t| t.name.as_str()), declared_connections(db))?,
                location: db.location.clone()?,
                encryption_key_secret: db.encryption.as_ref().map(|encryption| encryption.secret.clone()),
                encryption_previous_secret: db.encryption.as_ref().and_then(|encryption| encryption.previous.clone()),
                tables: placed
                    .iter()
                    .filter(|(_, home)| std::ptr::eq(*home, db))
                    .map(|(table, _)| table.name().name.clone())
                    .collect(),
            })
        })
        .collect())
}

/// Every table of the program, the root module's and every imported
/// module's, with the database it lives in, placed through each module's
/// own view of its imports.
fn placed_tables<'m>(
    file: &'m corvid_ast::File,
    modules: &'m corvid_resolve::ModuleResolution,
) -> Vec<(&'m corvid_ast::TableDecl, &'m corvid_ast::DatabaseDecl)> {
    let mut loaded: Vec<&corvid_resolve::ResolvedModule> = modules.all_modules.values().collect();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    let views = std::iter::once((file, None)).chain(loaded.into_iter().map(|module| (module.file.as_ref(), Some(module))));
    let mut placed = Vec::new();
    for (module_file, module) in views {
        for decl in &module_file.decls {
            let Decl::Table(table) = decl else { continue };
            let imported = |database: &str| corvid_types::table_ops::imported_database(modules, module, database);
            if let Some(database) = corvid_types::table_ops::table_database_with(module_file, &table.name().name, &imported) {
                placed.push((table, database));
            }
        }
    }
    placed
}

/// What the migrations of the program at `source_path` must hold: every
/// database it declares and every table's shape, from
/// [`declared_databases`] and [`table_schemas`]. `corvid serve` checks these
/// at start, and a build carries the same value into a built server and job
/// runner, so neither derives the tables a second way.
pub fn declared_schemas(source: &str, source_path: &Path) -> Result<corvid_runtime::tables::DeclaredSchemas, Vec<Diagnostic>> {
    Ok(corvid_runtime::tables::DeclaredSchemas {
        databases: declared_databases(source, source_path)?.into_iter().map(|database| database.name).collect(),
        tables: table_schemas(source, source_path)?,
    })
}

/// The tables of the program at `source_path`, its own and those of every
/// module it imports, with their columns' checked types and `revision`
/// last, and the indexes its queries need. Tables in other modules count
/// because a `public database` is shared by import (B09 P11), so the
/// migrations for a database cover every table that lives in it. The
/// program must compile.
pub fn table_schemas(source: &str, source_path: &Path) -> Result<Vec<TableSchema>, Vec<Diagnostic>> {
    let (ir, file) = compile_program(source, source_path)?;
    let (modules, _, _) = crate::modules::resolve_module_graph(&file, source_path, &|_| None);
    let shapes = query_shapes(&ir);
    let placed = placed_tables(&file, &modules);
    let mut problems = Vec::new();
    for (i, (table, _)) in placed.iter().enumerate() {
        if placed[..i].iter().any(|(earlier, _)| earlier.name().name == table.name().name) {
            problems.push(Diagnostic {
                origin: None,
                span: corvid_ast::Span::new(0, 0),
                message: format!("two modules of this program each declare a table named `{}`; a database stores one table under each name", table.name().name),
                hint: Some("rename one of the tables".into()),
                code: "E0650",
            });
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    // Each table's `searched approximately` columns (embeddings E3b-3).
    let approximate: Vec<(String, Vec<String>)> =
        placed.iter().map(|(table, _)| (table.name().name.clone(), table.approximate.iter().map(|c| c.name.clone()).collect())).collect();
    let mut schemas: Vec<TableSchema> = placed
        .into_iter()
        .filter_map(|(table, database)| {
            let record = ir.types.iter().find(|ty| ty.name == table.name().name)?;
            let engine = TableEngine::from_declaration(
                &database.engine.as_ref()?.name,
                database.tls.as_ref().map(|tls| tls.name.as_str()),
                declared_connections(database),
            )?;
            Some(TableSchema {
                name: record.name.clone(),
                keys: table.keys.iter().map(|key| key.name.clone()).collect(),
                columns: record.fields.iter().map(|field| TableColumn::of(field.name.clone(), &field.ty)).collect(),
                renamed: table.renamed.iter().map(|r| (r.field.name.clone(), r.from.name.clone())).collect(),
                retired: table.retired.iter().map(|name| name.name.clone()).collect(),
                engine,
                database: database.name.name.clone(),
                unique: table.unique.iter().map(|rule| rule.iter().map(|c| c.name.clone()).collect()).collect(),
                indexes: Vec::new(),
                embedding_models: embedding_models(&ir, record),
                numbered: table.numbered_key().is_some(),
            })
        })
        .collect();
    // A table is private to its module, so these are every query it gets.
    for schema in &mut schemas {
        let own: Vec<QueryShape> = shapes.iter().filter(|(table, _)| *table == schema.name).map(|(_, shape)| shape.clone()).collect();
        let columns: Vec<String> = schema.columns.iter().map(|column| column.name.clone()).collect();
        match derive_indexes(&schema.name, &schema.keys, &schema.unique, &columns, &own) {
            Ok(indexes) => schema.indexes = indexes,
            Err(message) => problems.push(Diagnostic { origin: None, span: corvid_ast::Span::new(0, 0), message, hint: None, code: "E0651" }),
        }
        let declared = approximate.iter().find(|(table, _)| *table == schema.name).map(|(_, columns)| columns.clone()).unwrap_or_default();
        for column in declared {
            match corvid_runtime::tables::approximate_index(&schema.name, &column) {
                Ok(index) => schema.indexes.push(index),
                // The approximate index's name would not fit Postgres's
                // identifiers (embeddings E3b-3).
                Err(message) => problems.push(Diagnostic { origin: None, span: corvid_ast::Span::new(0, 0), message, hint: None, code: "E0652" }),
            }
        }
    }
    if problems.is_empty() { Ok(schemas) } else { Err(problems) }
}

/// Each embedding column of `record` and the identity of its model, the
/// same identity an `embed` call's trace records (embeddings E3b).
fn embedding_models(ir: &corvid_ir::IrFile, record: &corvid_ir::IrType) -> Vec<(String, String)> {
    record
        .fields
        .iter()
        .filter_map(|field| {
            let of = match corvid_runtime::tables::untainted(&field.ty) {
                corvid_types::Type::Embedding(of) => of,
                corvid_types::Type::Option(inner) => match corvid_runtime::tables::untainted(inner) {
                    corvid_types::Type::Embedding(of) => of,
                    _ => return None,
                },
                _ => return None,
            };
            let identity = corvid_runtime::embedding_column::ir_embedding_identity(ir, &of.model)?;
            Some((field.name.clone(), identity))
        })
        .collect()
}

/// Every table of the program at `source_path`, its own and those of the
/// modules it imports, that has `Secret` columns, as table operations
/// reach it, with the compiled program. `corvid migrate rekey` (encryption
/// at rest K4b) runs over these. The program must compile.
pub fn sealed_tables(source: &str, source_path: &Path) -> Result<(IrFile, Vec<corvid_ir::IrTable>), Vec<Diagnostic>> {
    let (ir, file) = compile_program(source, source_path)?;
    let sealed = |record: &corvid_ir::IrType| record.fields.iter().any(|field| corvid_runtime::tables::is_sealed_column(&field.ty));
    let tables = tables_reached(&ir, &file, source_path, &sealed);
    Ok((ir, tables))
}

/// Every table of the compiled program `ir`, whose source is `source` at
/// `source_path`: its own and those of the modules it imports, as table
/// operations reach them. `corvid serve` checks each one exists before it
/// listens.
pub fn program_tables(ir: &IrFile, source: &str, source_path: &Path) -> Vec<corvid_ir::IrTable> {
    let Ok(tokens) = corvid_syntax::lex(source) else { return Vec::new() };
    let (file, _) = corvid_syntax::parse_file(&tokens);
    tables_reached(ir, &file, source_path, &|_| true)
}

/// The program's tables whose record `wanted` accepts, as table
/// operations reach them.
fn tables_reached(
    ir: &IrFile,
    file: &corvid_ast::File,
    source_path: &Path,
    wanted: &dyn Fn(&corvid_ir::IrType) -> bool,
) -> Vec<corvid_ir::IrTable> {
    let (modules, _, _) = crate::modules::resolve_module_graph(file, source_path, &|_| None);
    placed_tables(file, &modules)
        .into_iter()
        .filter_map(|(table, database)| {
            let record = ir.types.iter().find(|ty| ty.name == table.name().name)?;
            if !wanted(record) {
                return None;
            }
            Some(corvid_ir::IrTable {
                def_id: record.id,
                name: record.name.clone(),
                keys: table.keys.iter().map(|key| key.name.clone()).collect(),
                columns: record.fields.iter().map(|field| field.name.clone()).collect(),
                unique: table.unique.iter().map(|rule| rule.iter().map(|c| c.name.clone()).collect()).collect(),
                database: corvid_ir::ir_database(database)?,
                grounded: table.grounded,
            })
        })
        .collect()
}

/// What each query in the program asks of its table: the columns its
/// condition requires to be equal and the one it compares or orders by,
/// read from the condition's top-level `and`s. Anything under `or` or
/// `not` is left to the database to filter.
///
/// A route is named as its author wrote it (`GET /brakes`), not by the
/// agent the compiler makes for it: the names are shown in a migration's
/// comments and where a missing index stops a start.
fn query_shapes(ir: &IrFile) -> Vec<(String, QueryShape)> {
    let routes: HashMap<&str, String> = ir
        .servers
        .iter()
        .flat_map(|server| &server.routes)
        .map(|route| (route.handler_agent.as_str(), format!("{} {}", route.method.as_str(), route.path)))
        .collect();
    let mut shapes = Vec::new();
    corvid_ir::for_each_expr(ir, &mut |agent, expr| {
        if let IrExprKind::TableQuery { table, filter, order, .. } = &expr.kind {
            let mut shape = QueryShape { agent: routes.get(agent).cloned().unwrap_or_else(|| agent.to_string()), equal: Vec::new(), range: None, order: order.clone() };
            if let Some(filter) = filter {
                read_conjuncts(filter, &mut shape);
            }
            shapes.push((table.name.clone(), shape));
        }
    });
    shapes
}

fn read_conjuncts(filter: &IrTableFilter, shape: &mut QueryShape) {
    match filter {
        IrTableFilter::And(left, right) => {
            read_conjuncts(left, shape);
            read_conjuncts(right, shape);
        }
        IrTableFilter::Compare { column, op: QueryCompare::Eq, .. } | IrTableFilter::Column(column) => shape.equal.push(column.clone()),
        IrTableFilter::Compare { column, op: QueryCompare::Lt | QueryCompare::LtEq | QueryCompare::Gt | QueryCompare::GtEq, .. } => {
            shape.range.get_or_insert_with(|| column.clone());
        }
        _ => {}
    }
}

/// A `database` block's pool size, which the checker proved is declared
/// for Postgres and from 1 to 1000.
fn declared_connections(database: &corvid_ast::DatabaseDecl) -> Option<u32> {
    database.connections.and_then(|(count, _)| u32::try_from(count).ok())
}
