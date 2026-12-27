//! The types the rewrites turned into records, as the author wrote them.
//!
//! `rewrite_types` gives each distinct `Response<Body>`, `Conflict<Row>`
//! and `Ranked<Row>` a record of its own, which carries only the bare name
//! (`Response`). A message that names a type the author wrote must still
//! say `Response<String>`, so each rewrite notes here which record stands
//! for which written type, and a message names types through it.

use std::collections::HashMap;

use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;

/// Which record each rewrite made, and the type it stands for as written.
#[derive(Debug, Default, Clone)]
pub struct WrittenTypes {
    records: HashMap<DefId, Type>,
}

impl WrittenTypes {
    /// Note that the record `id` stands for `written`.
    pub(crate) fn record(&mut self, id: DefId, written: Type) {
        self.records.insert(id, written);
    }

    /// `ty`, from the rewritten program whose records are `types`, named
    /// as the author wrote it.
    pub fn name_among(&self, types: &[IrType], ty: &Type) -> String {
        let names: HashMap<DefId, &str> = types.iter().map(|decl| (decl.id, decl.name.as_str())).collect();
        self.name_with(&names, ty)
    }

    fn name_with(&self, names: &HashMap<DefId, &str>, ty: &Type) -> String {
        ty.display_name_with(&|id| match self.records.get(&id) {
            // A written type can hold another rewritten one, as
            // `Conflict<Response<String>>` does: name it the same way.
            Some(written) => Some(self.name_with(names, written)),
            None => names.get(&id).map(|name| name.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_types::{RANKED_RECORD_IDS, RESPONSE_RECORD_IDS};

    #[test]
    fn a_rewritten_type_inside_another_is_named_as_written() {
        let response = DefId(RESPONSE_RECORD_IDS.start);
        let ranked = DefId(RANKED_RECORD_IDS.start);
        let mut written = WrittenTypes::default();
        written.record(response, Type::Response(Box::new(Type::String)));
        written.record(ranked, Type::Ranked(Box::new(Type::Struct(response))));
        let list = Type::List(Box::new(Type::Struct(ranked)));
        assert_eq!(written.name_among(&[], &list), "List<Ranked<Response<String>>>");
    }
}
