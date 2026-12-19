//! The condition a live re-check reads under (live L2): after a commit
//! that wrote few rows, a `live` query reads only those rows, under its
//! own condition, so the database still decides which of them match.
//! The interpreter and a built server's route runner both build it here;
//! each converts a key's public JSON value to a column value its own way,
//! as it converts every value its queries compare.

use super::TableFilter;
use crate::db::DbValue;
use corvid_types::table_ops::QueryCompare;
use serde_json::Value as J;

/// The condition that keeps only the rows of `table` whose keys are in
/// `keys`, each a [`super::LiveRow`] key text: the JSON array of the key
/// fields' public JSON values, in the order of `key_fields`. `column`
/// converts one key field's value to the value its column compares.
pub fn written_keys_filter(
    table: &str,
    key_fields: &[String],
    keys: &[String],
    mut column: impl FnMut(&str, &J) -> Result<DbValue, String>,
) -> Result<TableFilter, String> {
    let mut any: Option<TableFilter> = None;
    for key in keys {
        let parts = match serde_json::from_str::<J>(key) {
            Ok(J::Array(parts)) if parts.len() == key_fields.len() => parts,
            _ => return Err(format!("`{key}` is not a key of table `{table}`")),
        };
        let mut all: Option<TableFilter> = None;
        for (name, part) in key_fields.iter().zip(&parts) {
            let test = TableFilter::Compare { column: name.clone(), op: QueryCompare::Eq, value: column(name, part)? };
            all = Some(match all {
                Some(left) => TableFilter::And(Box::new(left), Box::new(test)),
                None => test,
            });
        }
        let all = all.unwrap_or(TableFilter::Const(true));
        any = Some(match any {
            Some(left) => TableFilter::Or(Box::new(left), Box::new(all)),
            None => all,
        });
    }
    Ok(any.unwrap_or(TableFilter::Const(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(_: &str, value: &J) -> Result<DbValue, String> {
        value.as_i64().map(DbValue::Integer).ok_or_else(|| "not whole".to_string())
    }

    #[test]
    fn each_written_key_is_one_alternative() {
        let keys = ["board".to_string(), "card".to_string()];
        let filter = written_keys_filter("Card", &keys, &["[1,2]".into(), "[1,3]".into()], whole).unwrap();
        let eq = |column: &str, n| TableFilter::Compare { column: column.into(), op: QueryCompare::Eq, value: DbValue::Integer(n) };
        let both = |a, b| TableFilter::And(Box::new(eq("board", a)), Box::new(eq("card", b)));
        assert_eq!(filter, TableFilter::Or(Box::new(both(1, 2)), Box::new(both(1, 3))));
    }

    #[test]
    fn no_written_key_keeps_no_row() {
        assert_eq!(written_keys_filter("Card", &["card".into()], &[], whole).unwrap(), TableFilter::Const(false));
    }

    #[test]
    fn a_key_of_another_shape_is_refused() {
        let refused = written_keys_filter("Card", &["card".into()], &["[1,2]".into()], whole).unwrap_err();
        assert_eq!(refused, "`[1,2]` is not a key of table `Card`");
    }
}
