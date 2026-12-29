//! User organization is independent of the current scan, account visibility and sort order.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io, path::Path};

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organization {
    pub favorites: BTreeSet<u32>,
    pub collections: Vec<Collection>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    pub name: String,
    pub games: BTreeSet<u32>,
}
impl Collection {
    pub fn new(name: &str, games: impl IntoIterator<Item = u32>) -> Self {
        Self {
            name: name.trim().into(),
            games: games.into_iter().collect(),
        }
    }
}

pub fn toggle(set: &mut BTreeSet<u32>, app: u32) {
    if !set.remove(&app) {
        set.insert(app);
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= 32
        && !name.chars().any(char::is_control)
}
impl Organization {
    pub fn can_name(&self, name: &str, editing: Option<usize>) -> bool {
        let name = name.trim();
        let normalized = name.to_lowercase();
        valid_name(name)
            && !self
                .collections
                .iter()
                .enumerate()
                .any(|(i, c)| Some(i) != editing && c.name.to_lowercase() == normalized)
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = match crate::storage::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let saved: Self = serde_json::from_slice(&data)?;
        let mut names = BTreeSet::new();
        if saved.favorites.contains(&0)
            || saved.collections.iter().any(|c| {
                !valid_name(&c.name) || c.games.contains(&0) || !names.insert(c.name.to_lowercase())
            })
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(saved)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        crate::storage::save(path, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_case_insensitive_and_allow_case_only_rename() {
        let org = Organization {
            favorites: BTreeSet::new(),
            collections: vec![Collection::new("Ёж", []), Collection::new("Two", [])],
        };
        assert!(!org.can_name(" ёж ", None));
        assert!(org.can_name("ёж", Some(0)));
        assert!(!org.can_name("tWO", Some(0)));
        assert!(!org.can_name(" \t ", None));
        assert!(!org.can_name("ок\nно", None));
        assert!(org.can_name(&"п".repeat(32), None));
        assert!(!org.can_name(&"я".repeat(33), None));
    }
}
