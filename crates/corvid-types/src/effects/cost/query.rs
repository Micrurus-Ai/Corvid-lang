use super::*;

/// A `@budget` limit, exactly: a dollar limit as written, a numeric one
/// read exactly (exact money EM-3).
pub fn numeric_constraint_value(constraint: &EffectConstraint) -> Option<Decimal> {
    match constraint.value.as_ref()? {
        DimensionValue::Cost(value) => Some(*value),
        DimensionValue::Number(value) => Some(amount::from_number(*value)),
        _ => None,
    }
}

pub fn cost_path_for_dimension(tree: &CostTreeNode, dimension: &str) -> Vec<String> {
    match tree.kind {
        CostNodeKind::Agent | CostNodeKind::Sequence | CostNodeKind::Condition => tree
            .children
            .iter()
            .filter(|child| child.costs.get(dimension).copied().unwrap_or(Decimal::ZERO) > Decimal::ZERO)
            .flat_map(|child| cost_path_for_dimension(child, dimension))
            .collect(),
        CostNodeKind::Branch => tree
            .children
            .iter()
            .max_by_key(|child| child.costs.get(dimension).copied().unwrap_or(Decimal::ZERO))
            .map(|child| cost_path_for_dimension(child, dimension))
            .unwrap_or_default(),
        CostNodeKind::Loop { iterations } => {
            let mut path = tree
                .children
                .get(0)
                .map(|child| cost_path_for_dimension(child, dimension))
                .unwrap_or_default();
            if let Some(iterations) = iterations {
                if let Some(last) = path.last_mut() {
                    *last = format!("{last} × {iterations} iterations");
                }
            }
            path
        }
        // An approval costs nothing, so it is on no cost path.
        CostNodeKind::Approval | CostNodeKind::Table { .. } => Vec::new(),
        CostNodeKind::Tool | CostNodeKind::Prompt => vec![format!(
            "{} ({})",
            tree.name,
            format_numeric_dimension(dimension, tree.costs.get(dimension).copied().unwrap_or(Decimal::ZERO))
        )],
    }
}
