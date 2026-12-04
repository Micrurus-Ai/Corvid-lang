//! How the REPL writes types, confidence gates, dimension values and type
//! references in what it prints.

use corvid_types::Type;

pub(crate) fn display_type_rich(ty: &Type, symbols: &corvid_resolve::SymbolTable) -> String {
    match ty {
        Type::Struct(def_id) => {
            let entry = symbols.get(*def_id);
            entry.name.clone()
        }
        other => other.display_name(),
    }
}

pub(crate) fn format_confidence_gate(gate: &corvid_vm::ConfidenceGateStep) -> String {
    let status = if gate.triggered { "triggered" } else { "clear" };
    format!(
        " gate={:.3}/{:.3}:{status}",
        gate.actual.clamp(0.0, 1.0),
        gate.threshold.clamp(0.0, 1.0)
    )
}

pub(crate) fn append_confidence_gate_reason(line: &mut String, gate: &corvid_vm::ConfidenceGateStep) {
    if gate.triggered {
        line.push_str(&format!(
            "; confidence gate triggered because {:.3} < {:.3}",
            gate.actual.clamp(0.0, 1.0),
            gate.threshold.clamp(0.0, 1.0)
        ));
    } else {
        line.push_str(&format!(
            "; confidence gate stayed clear because {:.3} >= {:.3}",
            gate.actual.clamp(0.0, 1.0),
            gate.threshold.clamp(0.0, 1.0)
        ));
    }
}

pub(crate) fn format_dimension_value(value: &corvid_ast::DimensionValue) -> String {
    match value {
        corvid_ast::DimensionValue::Bool(value) => value.to_string(),
        corvid_ast::DimensionValue::Name(value) => value.clone(),
        corvid_ast::DimensionValue::Cost(value) => format!("${value:.4}"),
        corvid_ast::DimensionValue::Number(value) => format!("{value}"),
        corvid_ast::DimensionValue::Streaming { backpressure } => {
            format!("streaming({})", backpressure.label())
        }
        corvid_ast::DimensionValue::ConfidenceGated {
            threshold,
            above,
            below,
        } => {
            format!("autonomous_if_confident({threshold:.3}, above={above}, below={below})")
        }
    }
}

pub(crate) fn format_typeref(ty: &corvid_ast::TypeRef) -> String {
    ty.source_text()
}
