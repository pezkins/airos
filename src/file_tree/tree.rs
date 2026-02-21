use std::path::{Path, PathBuf};

/// Directories to skip during recursive walk.
const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    ".claude",
    "__pycache__",
    ".venv",
    "dist",
    "build",
];

/// A flattened node in the file tree.
#[derive(Debug, Clone)]
pub struct TreeNode {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
    pub expanded: bool,
}

/// File tree state: a flat list of visible nodes built from a recursive directory walk.
pub struct FileTree {
    pub root: PathBuf,
    pub nodes: Vec<TreeNode>,
    pub scroll_offset: usize,
    pub selected: usize,
}

impl FileTree {
    /// Build a new file tree rooted at the given directory.
    pub fn new(root: &Path) -> Self {
        let mut tree = Self {
            root: root.to_path_buf(),
            nodes: Vec::new(),
            scroll_offset: 0,
            selected: 0,
        };
        tree.rebuild();
        tree
    }

    /// Rebuild the flat node list from disk.
    pub fn rebuild(&mut self) {
        self.nodes.clear();

        // Insert the root directory as the top-level node, expanded.
        let root_name = self
            .root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.root.display().to_string());

        self.nodes.push(TreeNode {
            path: self.root.clone(),
            name: root_name,
            is_dir: true,
            depth: 0,
            expanded: true,
        });

        // Walk children at depth 1.
        self.walk_dir(&self.root.clone(), 1);
    }

    fn walk_dir(&mut self, dir: &Path, depth: usize) {
        let mut entries: Vec<_> = match std::fs::read_dir(dir) {
            Ok(iter) => iter.filter_map(|e| e.ok()).collect(),
            Err(_) => return,
        };

        // Sort: directories first, then alphabetical.
        entries.sort_by(|a, b| {
            let a_is_dir = a.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let b_is_dir = b.file_type().map(|t| t.is_dir()).unwrap_or(false);
            b_is_dir.cmp(&a_is_dir).then_with(|| {
                a.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().to_string_lossy().to_lowercase())
            })
        });

        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);

            // Skip hidden files at root level (except important ones).
            if name.starts_with('.') && depth <= 1 {
                continue;
            }

            // Skip excluded directories.
            if is_dir && SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }

            self.nodes.push(TreeNode {
                path: path.clone(),
                name,
                is_dir,
                depth,
                expanded: is_dir && depth < 2, // Auto-expand first level only.
            });

            // Recurse into expanded directories.
            if is_dir && depth < 2 {
                self.walk_dir(&path, depth + 1);
            }
        }
    }

    /// Toggle expand/collapse on the selected node if it's a directory.
    pub fn toggle_selected(&mut self) {
        if self.selected >= self.nodes.len() {
            return;
        }
        let node = &self.nodes[self.selected];
        if !node.is_dir {
            return;
        }

        let was_expanded = node.expanded;
        let path = node.path.clone();
        let depth = node.depth;

        self.nodes[self.selected].expanded = !was_expanded;

        if was_expanded {
            // Collapse: remove all children (nodes with greater depth immediately following).
            let remove_start = self.selected + 1;
            let mut remove_end = remove_start;
            while remove_end < self.nodes.len() && self.nodes[remove_end].depth > depth {
                remove_end += 1;
            }
            self.nodes.drain(remove_start..remove_end);
        } else {
            // Expand: insert children after this node.
            let insert_pos = self.selected + 1;
            let mut children = Vec::new();
            Self::collect_children(&path, depth + 1, &mut children);
            for (i, child) in children.into_iter().enumerate() {
                self.nodes.insert(insert_pos + i, child);
            }
        }
    }

    fn collect_children(dir: &Path, depth: usize, out: &mut Vec<TreeNode>) {
        let mut entries: Vec<_> = match std::fs::read_dir(dir) {
            Ok(iter) => iter.filter_map(|e| e.ok()).collect(),
            Err(_) => return,
        };

        entries.sort_by(|a, b| {
            let a_is_dir = a.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let b_is_dir = b.file_type().map(|t| t.is_dir()).unwrap_or(false);
            b_is_dir.cmp(&a_is_dir).then_with(|| {
                a.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().to_string_lossy().to_lowercase())
            })
        });

        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);

            if name.starts_with('.') {
                continue;
            }
            if is_dir && SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }

            out.push(TreeNode {
                path,
                name,
                is_dir,
                depth,
                expanded: false,
            });
        }
    }

    /// Move selection up.
    pub fn select_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    /// Move selection down.
    pub fn select_down(&mut self) {
        if self.selected + 1 < self.nodes.len() {
            self.selected += 1;
        }
    }

    /// Ensure the selected item is visible given the viewport height.
    pub fn ensure_visible(&mut self, viewport_height: usize) {
        if viewport_height == 0 {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + viewport_height {
            self.scroll_offset = self.selected - viewport_height + 1;
        }
    }
}
