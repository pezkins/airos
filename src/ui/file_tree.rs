use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

use crate::file_tree::highlight::ChangeTracker;
use crate::file_tree::tree::FileTree;

/// Widget that renders the file tree sidebar with fade-highlighted changes.
pub struct FileTreeWidget<'a> {
    tree: &'a FileTree,
    tracker: &'a ChangeTracker,
    focused: bool,
}

impl<'a> FileTreeWidget<'a> {
    pub fn new(tree: &'a FileTree, tracker: &'a ChangeTracker, focused: bool) -> Self {
        Self {
            tree,
            tracker,
            focused,
        }
    }
}

impl Widget for FileTreeWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.height == 0 || area.width == 0 {
            return;
        }

        let viewport_height = area.height as usize;

        for (i, node) in self
            .tree
            .nodes
            .iter()
            .skip(self.tree.scroll_offset)
            .take(viewport_height)
            .enumerate()
        {
            let y = area.y + i as u16;
            let is_selected = self.tree.scroll_offset + i == self.tree.selected;

            // Indentation
            let indent = "  ".repeat(node.depth);

            // Compute base name style based on highlight intensity.
            let intensity = self.tracker.intensity(&node.path);
            let name_style = if intensity > 0.0 {
                // Solid orange for changed files.
                Style::default().fg(Color::Rgb(255, 165, 0))
            } else {
                // White for both files and directory names.
                Style::default().fg(Color::White)
            };

            // Selection styling.
            let apply_selection = |s: Style| -> Style {
                if is_selected && self.focused {
                    s.bg(Color::DarkGray).add_modifier(Modifier::BOLD)
                } else {
                    s
                }
            };

            let max_x = area.x + area.width;
            let mut x = area.x;

            // Write indentation (white/neutral).
            for ch in indent.chars() {
                if x >= max_x {
                    break;
                }
                buf[(x, y)]
                    .set_symbol(&ch.to_string())
                    .set_style(apply_selection(Style::default()));
                x += 1;
            }

            // Write icon — blue arrow for dirs, spaces for files.
            if node.is_dir {
                let arrow = if node.expanded { "v" } else { ">" };
                let arrow_style = apply_selection(Style::default().fg(Color::Blue));
                if x < max_x {
                    buf[(x, y)]
                        .set_symbol(arrow)
                        .set_style(arrow_style);
                    x += 1;
                }
                if x < max_x {
                    buf[(x, y)]
                        .set_symbol(" ")
                        .set_style(apply_selection(Style::default()));
                    x += 1;
                }
            } else {
                // Two spaces for file indent (no icon).
                for _ in 0..2 {
                    if x >= max_x {
                        break;
                    }
                    buf[(x, y)]
                        .set_symbol(" ")
                        .set_style(apply_selection(Style::default()));
                    x += 1;
                }
            }

            // Write name with appropriate style.
            let styled_name = apply_selection(name_style);
            for ch in node.name.chars() {
                if x >= max_x {
                    break;
                }
                buf[(x, y)]
                    .set_symbol(&ch.to_string())
                    .set_style(styled_name);
                x += 1;
            }
        }
    }
}
