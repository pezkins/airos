use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The diff status of a single line in the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStatus {
    Context,
    Added,
    Deleted,
}

/// A single displayable line in the file viewer.
#[derive(Debug, Clone)]
pub struct ViewerLine {
    pub content: String,
    pub status: LineStatus,
    /// Line number in the current file. None for deleted lines.
    pub line_number: Option<usize>,
}

/// A wrapped segment of a ViewerLine for word-wrap display.
#[derive(Debug, Clone)]
pub struct WrappedLine {
    /// Index into `FileViewer::lines`.
    pub viewer_line_idx: usize,
    /// The text segment to display.
    pub segment: String,
    /// True if this is a continuation of the previous line (not the first segment).
    pub is_continuation: bool,
}

/// Parsed diff result.
struct DiffResult {
    /// 1-indexed line numbers that were added in the current file.
    added_lines: HashSet<usize>,
    /// Deleted line chunks: (insert_after_line_number, deleted_line_contents).
    deleted_chunks: Vec<(usize, Vec<String>)>,
}

/// State for the file viewer overlay.
pub struct FileViewer {
    #[allow(dead_code)]
    pub path: PathBuf,
    pub file_name: String,
    pub lines: Vec<ViewerLine>,
    pub wrapped_lines: Vec<WrappedLine>,
    pub wrap: bool,
    pub scroll_offset: usize,
    pub h_scroll: usize,
    content_width: usize,
}

impl FileViewer {
    /// Open a file for viewing. Returns None if the file can't be read.
    pub fn open(path: &Path, working_dir: &Path) -> Option<Self> {
        let content = std::fs::read_to_string(path).ok()?;

        // Check for binary content (null bytes).
        if content.contains('\0') {
            return None;
        }

        let file_name = path
            .strip_prefix(working_dir)
            .unwrap_or(path)
            .display()
            .to_string();

        let file_lines: Vec<&str> = content.lines().collect();
        let diff = compute_diff(path, working_dir, file_lines.len());

        let lines = build_viewer_lines(&file_lines, diff.as_ref());

        Some(Self {
            path: path.to_path_buf(),
            file_name,
            lines,
            wrapped_lines: Vec::new(),
            wrap: true,
            scroll_offset: 0,
            h_scroll: 0,
            content_width: 0,
        })
    }

    /// Total number of displayable lines (respects wrap mode).
    pub fn display_line_count(&self) -> usize {
        if self.wrap && !self.wrapped_lines.is_empty() {
            self.wrapped_lines.len()
        } else {
            self.lines.len()
        }
    }

    pub fn scroll_down(&mut self, amount: usize) {
        let max = self.display_line_count().saturating_sub(1);
        self.scroll_offset = self.scroll_offset.saturating_add(amount).min(max);
    }

    pub fn scroll_up(&mut self, amount: usize) {
        self.scroll_offset = self.scroll_offset.saturating_sub(amount);
    }

    pub fn scroll_right(&mut self, amount: usize) {
        if !self.wrap {
            self.h_scroll = self.h_scroll.saturating_add(amount);
        }
    }

    pub fn scroll_left(&mut self, amount: usize) {
        if !self.wrap {
            self.h_scroll = self.h_scroll.saturating_sub(amount);
        }
    }

    pub fn scroll_to_bottom(&mut self, viewport_height: usize) {
        self.scroll_offset = self.display_line_count().saturating_sub(viewport_height);
    }

    /// Toggle word wrap on/off.
    pub fn toggle_wrap(&mut self) {
        self.wrap = !self.wrap;
        self.scroll_offset = 0;
        if self.wrap {
            self.recompute_wrapped(self.content_width);
        }
    }

    /// Recompute wrapped lines for the given content width.
    pub fn recompute_wrapped(&mut self, content_width: usize) {
        self.content_width = content_width;
        if content_width == 0 {
            self.wrapped_lines.clear();
            return;
        }

        let mut wrapped = Vec::new();
        for (idx, line) in self.lines.iter().enumerate() {
            let chars: Vec<char> = line.content.chars().collect();
            if chars.is_empty() {
                wrapped.push(WrappedLine {
                    viewer_line_idx: idx,
                    segment: String::new(),
                    is_continuation: false,
                });
            } else {
                let mut start = 0;
                let mut first = true;
                while start < chars.len() {
                    let end = (start + content_width).min(chars.len());
                    let segment: String = chars[start..end].iter().collect();
                    wrapped.push(WrappedLine {
                        viewer_line_idx: idx,
                        segment,
                        is_continuation: !first,
                    });
                    first = false;
                    start = end;
                }
            }
        }
        self.wrapped_lines = wrapped;
    }
}

/// Build the merged list of viewer lines with deleted lines interleaved.
fn build_viewer_lines(file_lines: &[&str], diff: Option<&DiffResult>) -> Vec<ViewerLine> {
    let mut lines = Vec::new();

    match diff {
        Some(diff) => {
            // Build a map of deleted chunks keyed by the line number they appear after.
            let mut delete_map: HashMap<usize, &Vec<String>> = HashMap::new();
            for (after_line, deleted) in &diff.deleted_chunks {
                delete_map.insert(*after_line, deleted);
            }

            // Insert deleted lines that appear before line 1 (deletions at the top of file).
            if let Some(deleted) = delete_map.get(&0) {
                for d in *deleted {
                    lines.push(ViewerLine {
                        content: d.replace('\t', "    "),
                        status: LineStatus::Deleted,
                        line_number: None,
                    });
                }
            }

            for (i, &line) in file_lines.iter().enumerate() {
                let line_num = i + 1; // 1-indexed

                let status = if diff.added_lines.contains(&line_num) {
                    LineStatus::Added
                } else {
                    LineStatus::Context
                };

                lines.push(ViewerLine {
                    content: line.replace('\t', "    "),
                    status,
                    line_number: Some(line_num),
                });

                // Insert any deleted lines that belong after this line number.
                if let Some(deleted) = delete_map.get(&line_num) {
                    for d in *deleted {
                        lines.push(ViewerLine {
                            content: d.replace('\t', "    "),
                            status: LineStatus::Deleted,
                            line_number: None,
                        });
                    }
                }
            }
        }
        None => {
            // No diff available — plain content.
            for (i, &line) in file_lines.iter().enumerate() {
                lines.push(ViewerLine {
                    content: line.replace('\t', "    "),
                    status: LineStatus::Context,
                    line_number: Some(i + 1),
                });
            }
        }
    }

    lines
}

/// Run git diff on a file and parse the unified diff output.
/// Tries multiple strategies to detect changes.
fn compute_diff(path: &Path, working_dir: &Path, total_lines: usize) -> Option<DiffResult> {
    // Strategy 1: git diff HEAD (tracked file with uncommitted changes).
    if let Some(result) = try_git_diff(path, working_dir, &["diff", "HEAD", "--no-color", "-U0", "--"]) {
        return Some(result);
    }

    // Strategy 2: git diff (staged changes vs working tree).
    if let Some(result) = try_git_diff(path, working_dir, &["diff", "--no-color", "-U0", "--"]) {
        return Some(result);
    }

    // Strategy 3: check if file is untracked (new file in a git repo).
    if is_untracked_file(path, working_dir) {
        // Entire file is new — mark all lines as Added.
        let mut added_lines = HashSet::new();
        for i in 1..=total_lines {
            added_lines.insert(i);
        }
        return Some(DiffResult {
            added_lines,
            deleted_chunks: Vec::new(),
        });
    }

    None
}

/// Try running a git diff command and parse the output.
fn try_git_diff(path: &Path, working_dir: &Path, args: &[&str]) -> Option<DiffResult> {
    let output = Command::new("git")
        .args(args)
        .arg(path)
        .current_dir(working_dir)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.trim().is_empty() {
        return None;
    }

    Some(parse_unified_diff(&stdout))
}

/// Check if a file is untracked in git (exists in a repo but never committed).
fn is_untracked_file(path: &Path, working_dir: &Path) -> bool {
    let output = Command::new("git")
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(path)
        .current_dir(working_dir)
        .output();

    match output {
        Ok(o) => !o.status.success(), // Non-zero exit = file is not tracked
        Err(_) => false,              // git not available
    }
}

/// Parse unified diff output into structured data.
fn parse_unified_diff(output: &str) -> DiffResult {
    let mut added_lines: HashSet<usize> = HashSet::new();
    let mut deleted_chunks: Vec<(usize, Vec<String>)> = Vec::new();

    let mut current_new_line: usize = 0;
    let mut pending_deletes: Vec<String> = Vec::new();
    let mut delete_insert_point: usize = 0;

    for line in output.lines() {
        if line.starts_with("@@") {
            // Flush pending deletes from previous hunk.
            if !pending_deletes.is_empty() {
                deleted_chunks.push((delete_insert_point, std::mem::take(&mut pending_deletes)));
            }

            // Parse hunk header: @@ -old_start[,old_count] +new_start[,new_count] @@
            if let Some((_, new_start)) = parse_hunk_header(line) {
                current_new_line = new_start;
                delete_insert_point = new_start.saturating_sub(1);
            }
        } else if line.starts_with("---") || line.starts_with("+++") || line.starts_with('\\') {
            // File headers or "no newline" marker — skip.
        } else if line.starts_with('-') {
            pending_deletes.push(line[1..].to_string());
        } else if line.starts_with('+') {
            // Flush deletes before this added line.
            if !pending_deletes.is_empty() {
                deleted_chunks.push((
                    current_new_line.saturating_sub(1),
                    std::mem::take(&mut pending_deletes),
                ));
            }
            added_lines.insert(current_new_line);
            delete_insert_point = current_new_line;
            current_new_line += 1;
        }
    }

    // Flush remaining deletes.
    if !pending_deletes.is_empty() {
        deleted_chunks.push((delete_insert_point, pending_deletes));
    }

    DiffResult {
        added_lines,
        deleted_chunks,
    }
}

/// Parse a hunk header like `@@ -10,3 +15,4 @@` and return (old_start, new_start).
fn parse_hunk_header(line: &str) -> Option<(usize, usize)> {
    // Find the ranges between @@ markers.
    let trimmed = line.trim_start_matches('@').trim_start();
    let parts: Vec<&str> = trimmed.splitn(3, ' ').collect();
    if parts.len() < 2 {
        return None;
    }

    let old_range = parts[0].trim_start_matches('-');
    let new_range = parts[1].trim_start_matches('+');

    let old_start = old_range
        .split(',')
        .next()?
        .parse::<usize>()
        .ok()?;

    let new_start = new_range
        .split(',')
        .next()?
        .split(' ')
        .next()?
        .parse::<usize>()
        .ok()?;

    Some((old_start, new_start))
}
