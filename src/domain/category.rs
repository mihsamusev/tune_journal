//! Completion categories and the vault layout that maps them to stage folders.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use super::bounce::{BouncePattern, default_patterns};

/// A project's completion stage. For now categories differ only in which folders hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// Sketches not yet taken further.
    RawIdeas,
    /// Being worked on.
    InProgress,
    /// Finished but not released.
    Done,
    /// Released.
    Released,
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Self; 4] = [Self::RawIdeas, Self::InProgress, Self::Done, Self::Released];

    /// Name shown in the UI.
    pub const fn label(self) -> &'static str {
        match self {
            Self::RawIdeas => "Raw ideas",
            Self::InProgress => "In progress",
            Self::Done => "Done",
            Self::Released => "Released",
        }
    }

    /// Key used in the config file.
    pub const fn config_key(self) -> &'static str {
        match self {
            Self::RawIdeas => "raw_ideas",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Released => "released",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A stage folder's name: a single path component directly under the vault root.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StageFolder(String);

impl StageFolder {
    /// Accepts a plain folder name; rejects empty names, `.`/`..` and anything with a separator.
    pub fn parse(name: &str) -> Result<Self, LayoutError> {
        let is_plain =
            !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']);
        if is_plain {
            Ok(Self(name.to_owned()))
        } else {
            Err(LayoutError::InvalidFolderName(name.to_owned()))
        }
    }

    /// The folder name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where each category's projects live: the vault root and, per category, one or more stage folders.
/// The first folder of a category is where projects moved into it go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
    folders: Vec<(Category, Vec<StageFolder>)>,
    bounce_patterns: Vec<BouncePattern>,
}

impl Layout {
    /// Builds a layout from folder names per category. Every category needs at least one folder and no
    /// folder may be listed twice, so each scanned project has exactly one category.
    pub fn new(root: PathBuf, folders: &[(Category, Vec<String>)]) -> Result<Self, LayoutError> {
        let mut seen = HashSet::new();
        let mut parsed = Vec::with_capacity(Category::ALL.len());
        for category in Category::ALL {
            let names = folders
                .iter()
                .find(|(listed, _)| *listed == category)
                .map_or(&[][..], |(_, names)| names.as_slice());
            if names.is_empty() {
                return Err(LayoutError::EmptyCategory(category));
            }
            let mut stage_folders = Vec::with_capacity(names.len());
            for name in names {
                let folder = StageFolder::parse(name)?;
                if !seen.insert(folder.clone()) {
                    return Err(LayoutError::DuplicateFolder(name.clone()));
                }
                stage_folders.push(folder);
            }
            parsed.push((category, stage_folders));
        }
        Ok(Self {
            root,
            folders: parsed,
            bounce_patterns: default_patterns(),
        })
    }

    /// Replaces the default bounce patterns (an empty list finds no bounces).
    #[must_use]
    pub fn with_bounce_patterns(mut self, patterns: Vec<BouncePattern>) -> Self {
        self.bounce_patterns = patterns;
        self
    }

    /// How bounce files are named, in order of preference.
    pub fn bounce_patterns(&self) -> &[BouncePattern] {
        &self.bounce_patterns
    }

    /// The vault root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where projects moved into `category` go: its first stage folder.
    pub fn move_target(&self, category: Category) -> Option<PathBuf> {
        self.folders
            .iter()
            .find(|(listed, _)| *listed == category)
            .and_then(|(_, folders)| folders.first())
            .map(|folder| self.root.join(folder.as_str()))
    }

    /// Every stage folder's full path with its category.
    pub fn stage_paths(&self) -> impl Iterator<Item = (Category, PathBuf)> + '_ {
        self.folders.iter().flat_map(|(category, folders)| {
            folders
                .iter()
                .map(|folder| (*category, self.root.join(folder.as_str())))
        })
    }
}

/// A config's category mapping that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LayoutError {
    /// A category lists no folder.
    #[error("category \"{}\" lists no folder", .0.config_key())]
    EmptyCategory(Category),
    /// The same folder is listed twice.
    #[error("folder {0:?} is listed more than once")]
    DuplicateFolder(String),
    /// A folder entry is not a single folder name.
    #[error("{0:?} is not a folder name directly under the vault root")]
    InvalidFolderName(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// A layout with the raw ideas folder `__raw` and these folders for the other categories.
    fn layout(
        in_progress: &[&str],
        done: &[&str],
        released: &[&str],
    ) -> Result<Layout, LayoutError> {
        Layout::new(
            PathBuf::from("/vault"),
            &[
                (Category::RawIdeas, names(&["__raw"])),
                (Category::InProgress, names(in_progress)),
                (Category::Done, names(done)),
                (Category::Released, names(released)),
            ],
        )
    }

    #[test]
    fn stage_paths_cover_every_folder_in_category_order() {
        let layout = layout(&["__wip", "__ideas"], &["__done"], &["__released"]).unwrap();
        let paths: Vec<_> = layout.stage_paths().collect();
        assert_eq!(
            paths,
            [
                (Category::RawIdeas, PathBuf::from("/vault/__raw")),
                (Category::InProgress, PathBuf::from("/vault/__wip")),
                (Category::InProgress, PathBuf::from("/vault/__ideas")),
                (Category::Done, PathBuf::from("/vault/__done")),
                (Category::Released, PathBuf::from("/vault/__released")),
            ]
        );
    }

    #[test]
    fn projects_move_into_the_first_folder_of_a_category() {
        let layout = layout(&["__wip", "__ideas"], &["__done"], &["__released"]).unwrap();
        assert_eq!(
            layout.move_target(Category::InProgress),
            Some(PathBuf::from("/vault/__wip"))
        );
    }

    #[test]
    fn invalid_layouts_are_rejected_with_the_reason() {
        let cases = [
            (
                layout(&[], &["d"], &["r"]),
                LayoutError::EmptyCategory(Category::InProgress),
            ),
            (
                layout(&["a"], &["a"], &["r"]),
                LayoutError::DuplicateFolder("a".into()),
            ),
            (
                layout(&["a/b"], &["d"], &["r"]),
                LayoutError::InvalidFolderName("a/b".into()),
            ),
            (
                layout(&[".."], &["d"], &["r"]),
                LayoutError::InvalidFolderName("..".into()),
            ),
            (
                layout(&[""], &["d"], &["r"]),
                LayoutError::InvalidFolderName(String::new()),
            ),
        ];
        for (result, expected) in cases {
            assert_eq!(result, Err(expected));
        }
    }
}
