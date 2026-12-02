use super::super::compose::canonical_dimension_name;
use super::*;

pub fn render_cost_tree(
    tree: &CostTreeNode,
    budget_constraints: Option<&[EffectConstraint]>,
) -> String {
    let mut lines = Vec::new();
    render_cost_tree_lines(tree, "", true, &mut lines);

    if let Some(constraints) = budget_constraints {
        if !constraints.is_empty() {
            lines.push(String::new());
            for constraint in constraints {
                let dim = canonical_dimension_name(&constraint.dimension.name);
                let used = tree.costs.get(&dim).copied().unwrap_or(Decimal::ZERO);
                if let Some(limit) = numeric_constraint_value(constraint) {
                    // A share for reading, so a float is fine here; the
                    // check beside it compares the exact amounts.
                    let pct = if limit > Decimal::ZERO {
                        (used.to_float() / limit.to_float()) * 100.0
                    } else {
                        0.0
                    };
                    let status = if used <= limit { "✓" } else { "✗" };
                    lines.push(format!(
                        "{:8} budget: {:<10} used: {:<10} ({:.1}%) {status}",
                        dim,
                        format_numeric_dimension(&dim, limit),
                        format_numeric_dimension(&dim, used),
                        pct,
                    ));
                }
            }
        }
    }

    lines.join("\n")
}

fn render_cost_tree_lines(
    node: &CostTreeNode,
    prefix: &str,
    is_last: bool,
    lines: &mut Vec<String>,
) {
    let branch = if prefix.is_empty() {
        ""
    } else if is_last {
        "└── "
    } else {
        "├── "
    };
    lines.push(format!(
        "{prefix}{branch}{:<28} total: {:<10} tokens: {:<10} latency: {}",
        node.name,
        format_numeric_dimension("cost", node.costs.get("cost").copied().unwrap_or(Decimal::ZERO)),
        format_numeric_dimension("tokens", node.costs.get("tokens").copied().unwrap_or(Decimal::ZERO)),
        format_numeric_dimension(
            "latency_ms",
            node.costs.get("latency_ms").copied().unwrap_or(Decimal::ZERO)
        ),
    ));

    let next_prefix = if prefix.is_empty() {
        String::new()
    } else if is_last {
        format!("{prefix}    ")
    } else {
        format!("{prefix}│   ")
    };

    for (index, child) in node.children.iter().enumerate() {
        render_cost_tree_lines(child, &next_prefix, index + 1 == node.children.len(), lines);
    }
}

pub fn format_numeric_dimension(dimension: &str, value: Decimal) -> String {
    let rounded = |places: i64, value: Decimal| {
        value.round(places, corvid_decimal::RoundingMode::HalfEven).map_or_else(|_| value.to_string(), |value| value.to_string())
    };
    match dimension {
        "cost" => format!("${}", at_least_three_decimals(value)),
        "tokens" => rounded(0, value),
        "latency_ms" => match value.divide(&Decimal::from_int(1000), 1, corvid_decimal::RoundingMode::HalfEven) {
            Ok(seconds) => format!("{seconds}s"),
            Err(_) => format!("{value}ms"),
        },
        _ => at_least_three_decimals(value),
    }
}

/// `value` exactly, with at least three decimals: a $0.0002 step must not
/// read as `$0.000`, which looks free, nor a $0.0125 one as `$0.013`.
/// Every digit the amount has is shown; none is rounded away.
fn at_least_three_decimals(value: Decimal) -> String {
    let mut text = value.to_string();
    if !text.contains('.') {
        text.push('.');
    }
    // Trailing zeros past the third decimal say nothing.
    while text.ends_with('0') && text.len() - text.find('.').map_or(text.len(), |dot| dot + 1) > 3 {
        text.pop();
    }
    while text.len() - text.find('.').map_or(text.len(), |dot| dot + 1) < 3 {
        text.push('0');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::format_numeric_dimension;
    use corvid_decimal::Decimal;

    fn d(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    #[test]
    fn a_small_cost_is_never_shown_as_zero() {
        assert_eq!(format_numeric_dimension("cost", d("0.0002")), "$0.0002");
        assert_eq!(format_numeric_dimension("cost", d("0.0125")), "$0.0125");
        assert_eq!(format_numeric_dimension("cost", d("0.03")), "$0.030");
        assert_eq!(format_numeric_dimension("cost", d("0.1").checked_add(&d("0.2")).unwrap()), "$0.300");
        assert_eq!(format_numeric_dimension("cost", Decimal::ZERO), "$0.000");
        assert_eq!(format_numeric_dimension("cost", d("12.5")), "$12.500");
        assert_eq!(format_numeric_dimension("cost", d("0.00000015")), "$0.00000015", "every digit, none rounded away");
        assert_eq!(format_numeric_dimension("trust", d("0.00025")), "0.00025");
        assert_eq!(format_numeric_dimension("tokens", d("1500")), "1500");
        assert_eq!(format_numeric_dimension("latency_ms", d("2500")), "2.5s");
    }
}
