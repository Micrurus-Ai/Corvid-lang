//! Concrete copies of a checked record and a pure calculation, before
//! ownership analysis. The caller supplies globally resolved definition
//! IDs for formal types and reserves each concrete declaration's name
//! and ID before lowering its callers. No lookup by spelling or erasure.
use crate::{type_visit, IrAgent, IrType};
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq)]
pub enum InstanceError {
    WrongArity,
    DuplicateParameter(DefId),
    UnresolvedArgument,
    UnresolvedTemplate,
    NotACalculation,
}

/// Formal definitions here are local to the checked template. A
/// constructed type such as Pair<T> also receives a binding to the
/// concrete record reserved for this instance.
#[derive(Debug)]
pub struct Substitution(HashMap<DefId, Type>);

impl Substitution {
    pub fn new(parameters: &[DefId], arguments: &[Type]) -> Result<Self, InstanceError> {
        if parameters.len() != arguments.len() {
            return Err(InstanceError::WrongArity);
        }
        let mut bindings = HashMap::new();
        for (&formal, actual) in parameters.iter().zip(arguments) {
            if actual.mentions(&|ty| {
                matches!(ty, Type::Unknown)
                    || matches!(ty, Type::Struct(id) if parameters.contains(id))
            }) {
                return Err(InstanceError::UnresolvedArgument);
            }
            if bindings.insert(formal, actual.clone()).is_some() {
                return Err(InstanceError::DuplicateParameter(formal));
            }
        }
        Ok(Self(bindings))
    }

    fn rewrite(&self, walk: impl FnOnce(&mut dyn FnMut(&mut Type))) -> Result<(), InstanceError> {
        let mut unknown = false;
        walk(&mut |slot| {
            slot.replace_within(&mut |part| {
                unknown |= matches!(part, Type::Unknown);
                if let Type::Struct(id) = part {
                    if let Some(concrete) = self.0.get(id) {
                        *part = concrete.clone();
                        return true;
                    }
                }
                false
            });
        });
        if unknown {
            Err(InstanceError::UnresolvedTemplate)
        } else {
            Ok(())
        }
    }

    pub fn record(
        &self,
        template: &IrType,
        id: DefId,
        name: String,
    ) -> Result<IrType, InstanceError> {
        let mut copy = template.clone();
        copy.id = id;
        copy.name = name;
        self.rewrite(|visit| type_visit::record_slots(&mut copy, visit))?;
        Ok(copy)
    }

    pub fn calculation(
        &self,
        template: &IrAgent,
        id: DefId,
        name: String,
    ) -> Result<IrAgent, InstanceError> {
        if !template.pure_fn || template.extern_abi.is_some() {
            return Err(InstanceError::NotACalculation);
        }
        let mut copy = template.clone();
        copy.id = id;
        copy.name = name;
        copy.borrow_sig = None;
        self.rewrite(|visit| type_visit::agent_slots(&mut copy, visit))?;
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_must_be_concrete_and_belong_to_distinct_parameters() {
        let t = DefId(1);
        let u = DefId(2);
        assert_eq!(
            Substitution::new(&[t], &[]).unwrap_err(),
            InstanceError::WrongArity
        );
        assert_eq!(
            Substitution::new(&[t, t], &[Type::Int, Type::String]).unwrap_err(),
            InstanceError::DuplicateParameter(t)
        );
        for unresolved in [Type::Unknown, Type::Struct(t), Type::Struct(u)] {
            let nested = Type::List(Box::new(unresolved));
            assert_eq!(
                Substitution::new(&[t, u], &[nested, Type::Int]).unwrap_err(),
                InstanceError::UnresolvedArgument
            );
        }
    }

    #[test]
    fn nested_fields_keep_their_wrappers_and_unrelated_records() {
        let t = DefId(1);
        let mut slot = Type::Result(
            Box::new(Type::Grounded(Box::new(Type::Struct(t)))),
            Box::new(Type::Struct(DefId(2))),
        );
        let subst = Substitution::new(&[t], &[Type::String]).unwrap();
        subst.rewrite(|visit| visit(&mut slot)).unwrap();
        assert_eq!(
            slot,
            Type::Result(
                Box::new(Type::Grounded(Box::new(Type::String))),
                Box::new(Type::Struct(DefId(2)))
            )
        );
        assert_eq!(
            subst.rewrite(|visit| visit(&mut Type::Unknown)),
            Err(InstanceError::UnresolvedTemplate)
        );
    }
}
