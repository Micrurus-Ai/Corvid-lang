//! Exact nearest-neighbour ranking for `Table.nearest(...)` (embeddings
//! E2c): every candidate row is scored by cosine similarity to the query
//! vector, and the rows are returned best first. Exact, so the result is
//! the same on every run and every engine; ties keep the order the rows
//! came in (key order), so a replay ranks them the same way.

/// The cosine similarity of `a` and `b`, from -1 to 1, computed in 64-bit
/// floats. A zero vector has no direction, so it has no similarity to
/// anything and is refused by name rather than scored 0 or NaN.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> Result<f64, String> {
    if a.len() != b.len() {
        return Err(format!("a vector of {} numbers cannot be compared with one of {}", a.len(), b.len()));
    }
    let (mut dot, mut norm_a, mut norm_b) = (0.0f64, 0.0f64, 0.0f64);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return Err("a vector of all zeros has no direction, so it is not close to anything".to_string());
    }
    // Rounding can carry a parallel pair a hair past 1.
    Ok((dot / (norm_a.sqrt() * norm_b.sqrt())).clamp(-1.0, 1.0))
}

/// `rows` ranked by closeness to `query`, best first, with each one's
/// score, keeping at most `take`. Rows with equal scores keep their order.
pub fn rank_nearest<T>(query: &[f32], rows: Vec<(T, Vec<f32>)>, take: Option<usize>) -> Result<Vec<(T, f64)>, String> {
    let mut scored = rows
        .into_iter()
        .map(|(row, vector)| cosine_similarity(query, &vector).map(|score| (row, score)))
        .collect::<Result<Vec<_>, _>>()?;
    // Stable, and `total_cmp` orders every finite score.
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some(take) = take {
        scored.truncate(take);
    }
    Ok(scored)
}

/// The SQL function `nearest` ranks by on SQLite: the cosine similarity of
/// a stored vector and the query vector, both in Corvid's stored form
/// (`embedding_column`), by [`cosine_similarity`], the formula the
/// interpreter's ranking uses, so SQLite orders rows exactly as Corvid
/// scores them. SQLite keeps only the best `LIMIT` rows while it sorts, so
/// a search reads at most `take` rows into the interpreter whatever the
/// table's size. The query carries its model's identity, and a stored
/// vector made by another model stops the search by name instead of being
/// ranked: a row a search skips is still checked.
pub const SQLITE_COSINE: &str = "corvid_cosine";

pub fn register_sqlite_cosine(connection: &rusqlite::Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    connection.create_scalar_function(SQLITE_COSINE, 2, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |context| {
        let refuse = |message: String| rusqlite::Error::UserFunctionError(message.into());
        let stored: Vec<u8> = context.get(0)?;
        let query: Vec<u8> = context.get(1)?;
        if !crate::embedding_column::same_model(&stored, &query) {
            return Err(refuse(
                "a stored vector was made by another model than the search's, so it is not comparable; embed the text again with the table's model"
                    .to_string(),
            ));
        }
        let stored = crate::embedding_column::numbers(&stored).map_err(refuse)?;
        let query = crate::embedding_column::numbers(&query).map_err(refuse)?;
        cosine_similarity(&query, &stored).map_err(refuse)
    })
}

/// A `nearest` search's rows, best first, each with its score: what both
/// engines answer `Table.nearest(...)` with (embeddings E2c). The database
/// ranks and takes on both engines, so only the best rows are read; each
/// stored vector is then read back for the column's model and scored by
/// the one formula, [`rank_nearest`]. A row whose optional vector is not
/// made yet is not a candidate. The query's identity is the column's
/// declared model's, filled in here, so SQLite refuses a stored vector of
/// another model even in a row it does not return.
impl crate::Runtime {
    pub async fn answer_nearest(
        &self,
        table: &super::DeclaredTable,
        target: &super::TableRef<'_>,
        mut query: super::TableQuery,
    ) -> Result<Vec<(super::Row, f64)>, crate::RuntimeError> {
        let other = crate::RuntimeError::Other;
        if let Some(count) = query.take {
            super::refuse_negative_take(&table.name, count)?;
        }
        let Some(nearest) = query.nearest.as_mut() else {
            return Err(other(format!("a `{}` query ranks by no column; internal compiler error", table.name)));
        };
        let column = nearest.column.clone();
        let holds_none = || other(format!("column `{column}` of table `{}` holds no embedding", table.name));
        let at = table.columns.iter().position(|name| *name == column).ok_or_else(holds_none)?;
        let (super::ColumnKind::Embedding { dimension }, Some(model)) = (table.kinds[at], table.embedding_models.get(at).cloned().flatten()) else {
            return Err(holds_none());
        };
        let identity = self
            .embedding_identity(&model)
            .ok_or_else(|| other(format!("the model `{model}` was not registered as an embedding model")))?;
        nearest.identity = identity.clone();
        let against = nearest.vector.clone();
        let rows = self.table_query(target, &query).await?;
        let mut candidates = Vec::with_capacity(rows.len());
        for row in rows {
            let stored = row.get(at).cloned().ok_or_else(holds_none)?;
            if table.nullable[at] && stored == crate::db::DbValue::Null {
                continue;
            }
            let vector = crate::embedding_column::vector_from_column(&model, &identity, dimension, stored)
                .map_err(|reason| other(format!("column `{column}` of table `{}`: {reason}", table.name)))?;
            let corvid_models::TensorData::Float32(values) = vector.data else { return Err(holds_none()) };
            candidates.push((row, values));
        }
        let take = query.take.map(|count| usize::try_from(count).unwrap_or(usize::MAX));
        rank_nearest(&against, candidates, take).map_err(|reason| other(format!("`{}.nearest` by `{column}`: {reason}", table.name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_ranked_best_first_and_ties_keep_their_order() {
        let rows = vec![("far", vec![0.0, 1.0]), ("near", vec![1.0, 0.1]), ("same_a", vec![1.0, 0.0]), ("same_b", vec![2.0, 0.0])];
        let ranked = rank_nearest(&[1.0, 0.0], rows, Some(3)).unwrap();
        let names: Vec<&str> = ranked.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["same_a", "same_b", "near"]);
        assert_eq!(ranked[0].1, 1.0);
        assert!(ranked[2].1 < 1.0 && ranked[2].1 > 0.99);
    }

    #[test]
    fn opposite_vectors_score_minus_one_and_zero_vectors_are_refused() {
        assert_eq!(cosine_similarity(&[1.0, 0.0], &[-1.0, 0.0]).unwrap(), -1.0);
        assert!(cosine_similarity(&[0.0, 0.0], &[1.0, 0.0]).unwrap_err().contains("all zeros"));
        assert!(cosine_similarity(&[1.0], &[1.0, 0.0]).is_err());
    }
}
