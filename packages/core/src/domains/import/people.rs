use std::collections::{BTreeSet, HashMap};

use uuid::Uuid;

use crate::shared::errors::{DomainError, DomainResult};

/// Who the people on the device are on the server.
#[derive(Debug, Default)]
pub struct Directory(HashMap<Uuid, (Uuid, String)>);

impl Directory {
    pub fn add(&mut self, local: Uuid, person: Uuid, name: &str) {
        self.0.insert(local, (person, name.to_owned()));
    }

    pub fn person(&self, local: Uuid) -> DomainResult<Uuid> {
        self.0
            .get(&local)
            .map(|(person, _)| *person)
            .ok_or_else(|| {
                DomainError::invalid("people", "Refers to a person who is not in the import.")
            })
    }

    pub fn everyone(&self, locals: &[Uuid]) -> DomainResult<Vec<Uuid>> {
        locals.iter().map(|local| self.person(*local)).collect()
    }

    /// Refuses two people of the device who are one on the server, because they have the same
    /// email or one has the caller's. Their amounts would be merged, or one would win silently.
    pub fn check_distinct(
        &self,
        field: &str,
        locals: impl IntoIterator<Item = Uuid>,
    ) -> DomainResult<()> {
        let mut seen: HashMap<Uuid, &str> = HashMap::new();
        for local in locals.into_iter().collect::<BTreeSet<_>>() {
            let Some((person, name)) = self.0.get(&local) else {
                continue;
            };
            if let Some(other) = seen.insert(*person, name) {
                return Err(DomainError::invalid(
                    field,
                    format!(
                        "“{other}” and “{name}” are the same person here, because they have the same email or one has yours. Merge them on this device first."
                    ),
                ));
            }
        }
        Ok(())
    }

    pub fn into_ids(self) -> HashMap<Uuid, Uuid> {
        self.0
            .into_iter()
            .map(|(local, (person, _))| (local, person))
            .collect()
    }
}
