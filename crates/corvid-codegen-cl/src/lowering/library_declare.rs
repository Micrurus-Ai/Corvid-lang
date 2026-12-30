//! A library's declarations, installed before its runtime starts.
//!
//! A compiled library's runtime starts at its first call, and is built
//! from the declarations the program embeds: its models' prices, its
//! `traces:` block and the model files it imports. Each exported agent's wrapper used to install them just
//! before starting the runtime itself, but a call through
//! `corvid_call_agent` starts the runtime before the wrapper runs, so the
//! runtime was built without them: the library ignored its declared prices
//! and where its `traces:` says to record (library failures LF-2b). One
//! exported function, `corvid_library_declare`, now installs them; the
//! runtime calls it before it starts, and each wrapper calls it too, for a
//! host that calls the exported symbol directly.

use super::*;

/// The exported name the runtime looks up in the library it runs in.
pub(crate) const LIBRARY_DECLARE_SYMBOL: &str = corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL;

/// Declare `corvid_library_declare() -> ()`.
pub(super) fn declare_library_declarations(module: &mut ObjectModule) -> Result<FuncId, CodegenError> {
    let sig = module.make_signature();
    module
        .declare_function(LIBRARY_DECLARE_SYMBOL, Linkage::Export, &sig)
        .map_err(|e| CodegenError::cranelift(format!("declare {LIBRARY_DECLARE_SYMBOL}: {e}"), Span::new(0, 0)))
}

/// Define it: install the model declarations, the `traces:` declaration,
/// the tables, the model imports and the Python calls the program embeds. The first installation counts.
pub(super) fn define_library_declarations(
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    func_id: FuncId,
    // The tables the library checks at its first call, and what its
    // migrations must hold (`corvid_library_start_tables`).
    start_tables: Option<&str>,
) -> Result<(), CodegenError> {
    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(
        UserFuncName::user(0, func_id.as_u32()),
        module.declarations().get_function_decl(func_id).signature.clone(),
    );
    let mut builder_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let entry = builder.create_block();
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let span = Span::new(0, 0);
        if let Some(declarations) = &runtime.model_declarations {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, declarations, span)?;
            let register = module.declare_func_in_func(runtime.register_models, builder.func);
            builder.ins().call(register, &[text]);
        }
        if let Some(declaration) = &runtime.traces_declaration {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, declaration, span)?;
            let register = module.declare_func_in_func(runtime.register_traces, builder.func);
            builder.ins().call(register, &[text]);
        }
        // What the build was made for, before the runtime is built.
        super::build_mark::emit_build_mark(&mut builder, module, runtime);
        // The library's rules, as a built program registers them.
        super::rule_entries::emit_register_rules(&mut builder, module, runtime);
        // The tables the library reaches, as a built program registers them
        // in its `main`.
        if let Some(tables) = &runtime.tables.declaration {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, tables, span)?;
            let register = module.declare_func_in_func(runtime.register_tables, builder.func);
            builder.ins().call(register, &[text]);
        }
        // The tables it checks at its first call, as a built program's
        // `main` checks them before it starts.
        if let Some(tables) = start_tables {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, tables, span)?;
            let keep = module.declare_func_in_func(runtime.library_start_tables, builder.func);
            builder.ins().call(keep, &[text]);
        }
        // The model files the library imports, opened beside it when it
        // starts (native local models NL-5).
        if let Some(imports) = &runtime.local_models_declaration {
            let text = super::prompt::emit_string_const(&mut builder, module, runtime, imports, span)?;
            let register = module.declare_func_in_func(runtime.register_local_models, builder.func);
            builder.ins().call(register, &[text]);
        }
        // The Python calls the library imports, installed and checked when
        // its first call starts its runtime, as a built program's `main`
        // installs them.
        super::entry::emit_register_python_calls(&mut builder, module, runtime, span)?;
        // Last: tell the runtime the declarations are in, so it does not
        // look this function up by name, which a host that links the
        // library statically has no export table for.
        let declared = module
            .declare_function(corvid_abi::CORVID_LIBRARY_DECLARED_SYMBOL, Linkage::Import, &module.make_signature())
            .map_err(|e| CodegenError::cranelift(format!("declare {}: {e}", corvid_abi::CORVID_LIBRARY_DECLARED_SYMBOL), span))?;
        let declared = module.declare_func_in_func(declared, builder.func);
        builder.ins().call(declared, &[]);
        builder.ins().return_(&[]);
        builder.finalize();
    }
    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| CodegenError::cranelift(format!("define {LIBRARY_DECLARE_SYMBOL}: {e:?}"), Span::new(0, 0)))
}
