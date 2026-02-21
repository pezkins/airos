use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Clear, Widget};

use crate::file_viewer::{FileViewer, LineStatus};

/// Width of the line number gutter (e.g. " 123 ").
const GUTTER_WIDTH: u16 = 6;
/// Width of the diff prefix column ("+" / "-" / " ").
const PREFIX_WIDTH: u16 = 2;

/// Full-screen overlay that renders file contents with diff highlighting.
pub struct FileViewerOverlay<'a> {
    viewer: &'a FileViewer,
}

impl<'a> FileViewerOverlay<'a> {
    pub fn new(viewer: &'a FileViewer) -> Self {
        Self { viewer }
    }
}

impl Widget for FileViewerOverlay<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 10 || area.height < 5 {
            return;
        }

        // Nearly full-screen with a 1-cell margin.
        let overlay = Rect {
            x: area.x + 1,
            y: area.y,
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(1), // leave room for status bar
        };

        // Clear background.
        Clear.render(overlay, buf);

        // Scroll position for the title.
        let total = self.viewer.display_line_count();
        let pos = self.viewer.scroll_offset + 1;
        let wrap_indicator = if self.viewer.wrap { " wrap" } else { "" };
        let title = format!(" {} [{}/{}]{} ", self.viewer.file_name, pos, total, wrap_indicator);

        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(Style::default().fg(Color::Cyan));

        let inner = block.inner(overlay);
        block.render(overlay, buf);

        if inner.width == 0 || inner.height == 0 {
            return;
        }

        // Reserve 1 row at the bottom for the hint bar.
        let content_height = inner.height.saturating_sub(1) as usize;
        let hint_y = inner.y + inner.height - 1;

        if self.viewer.wrap && !self.viewer.wrapped_lines.is_empty() {
            self.render_wrapped(inner, buf, content_height);
        } else {
            self.render_unwrapped(inner, buf, content_height);
        }

        // Hint bar at the bottom.
        let hint = if self.viewer.wrap {
            " j/k:scroll  g/G:top/bottom  w:unwrap  PgUp/PgDn  Esc/q:close"
        } else {
            " j/k:scroll  g/G:top/bottom  h/l:hscroll  w:wrap  PgUp/PgDn  Esc/q:close"
        };
        let hint_style = Style::default().fg(Color::DarkGray);
        write_str(buf, inner.x, hint_y, hint, hint_style, inner.x + inner.width);
    }
}

impl FileViewerOverlay<'_> {
    /// Render with word wrap enabled.
    fn render_wrapped(&self, inner: Rect, buf: &mut Buffer, content_height: usize) {
        for (i, wline) in self
            .viewer
            .wrapped_lines
            .iter()
            .skip(self.viewer.scroll_offset)
            .take(content_height)
            .enumerate()
        {
            let y = inner.y + i as u16;
            let source = &self.viewer.lines[wline.viewer_line_idx];

            let (prefix_char, line_style, gutter_style) = styles_for_status(source.status);

            // Fill the entire row with the background color for diff lines.
            if source.status != LineStatus::Context {
                let bg = line_style.bg.unwrap_or(Color::Reset);
                let fill_style = Style::default().bg(bg);
                for x in inner.x..inner.x + inner.width {
                    buf[(x, y)].set_symbol(" ").set_style(fill_style);
                }
            }

            if wline.is_continuation {
                // Continuation lines: empty gutter, no prefix, content only.
                let content_x = inner.x + GUTTER_WIDTH + PREFIX_WIDTH;
                write_str(buf, content_x, y, &wline.segment, line_style, inner.x + inner.width);
            } else {
                // First segment: show gutter + prefix + content.
                let gutter_str = match source.line_number {
                    Some(n) => format!("{:>4} ", n),
                    None => "     ".to_string(),
                };
                write_str(buf, inner.x, y, &gutter_str, gutter_style, inner.x + inner.width);

                let prefix_x = inner.x + GUTTER_WIDTH;
                let prefix_style = prefix_style_for_status(source.status);
                write_str(buf, prefix_x, y, prefix_char, prefix_style, inner.x + inner.width);

                let content_x = inner.x + GUTTER_WIDTH + PREFIX_WIDTH;
                write_str(buf, content_x, y, &wline.segment, line_style, inner.x + inner.width);
            }
        }
    }

    /// Render without word wrap (horizontal scroll).
    fn render_unwrapped(&self, inner: Rect, buf: &mut Buffer, content_height: usize) {
        for (i, line) in self
            .viewer
            .lines
            .iter()
            .skip(self.viewer.scroll_offset)
            .take(content_height)
            .enumerate()
        {
            let y = inner.y + i as u16;

            let (prefix_char, line_style, gutter_style) = styles_for_status(line.status);

            // Fill the entire row with the background color for diff lines.
            if line.status != LineStatus::Context {
                let bg = line_style.bg.unwrap_or(Color::Reset);
                let fill_style = Style::default().bg(bg);
                for x in inner.x..inner.x + inner.width {
                    buf[(x, y)].set_symbol(" ").set_style(fill_style);
                }
            }

            // Gutter: line number (right-aligned within GUTTER_WIDTH).
            let gutter_str = match line.line_number {
                Some(n) => format!("{:>4} ", n),
                None => "     ".to_string(),
            };
            write_str(buf, inner.x, y, &gutter_str, gutter_style, inner.x + inner.width);

            // Prefix: +, -, or space.
            let prefix_x = inner.x + GUTTER_WIDTH;
            let prefix_style = prefix_style_for_status(line.status);
            write_str(buf, prefix_x, y, prefix_char, prefix_style, inner.x + inner.width);

            // Content (with horizontal scroll).
            let content_x = inner.x + GUTTER_WIDTH + PREFIX_WIDTH;
            let content = &line.content;
            let h_scroll = self.viewer.h_scroll;
            let visible: String = content.chars().skip(h_scroll).collect();
            write_str(buf, content_x, y, &visible, line_style, inner.x + inner.width);
        }
    }
}

/// Return (prefix_char, line_style, gutter_style) for a line status.
fn styles_for_status(status: LineStatus) -> (&'static str, Style, Style) {
    match status {
        LineStatus::Added => (
            "+",
            Style::default()
                .fg(Color::Green)
                .bg(Color::Rgb(0, 35, 0)),
            Style::default()
                .fg(Color::DarkGray)
                .bg(Color::Rgb(0, 35, 0)),
        ),
        LineStatus::Deleted => (
            "-",
            Style::default()
                .fg(Color::Red)
                .bg(Color::Rgb(40, 0, 0)),
            Style::default()
                .fg(Color::DarkGray)
                .bg(Color::Rgb(40, 0, 0)),
        ),
        LineStatus::Context => (
            " ",
            Style::default().fg(Color::White),
            Style::default().fg(Color::DarkGray),
        ),
    }
}

/// Return the prefix style for a line status.
fn prefix_style_for_status(status: LineStatus) -> Style {
    match status {
        LineStatus::Added => Style::default()
            .fg(Color::Green)
            .bg(Color::Rgb(0, 35, 0))
            .add_modifier(Modifier::BOLD),
        LineStatus::Deleted => Style::default()
            .fg(Color::Red)
            .bg(Color::Rgb(40, 0, 0))
            .add_modifier(Modifier::BOLD),
        LineStatus::Context => Style::default().fg(Color::DarkGray),
    }
}

fn write_str(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style, max_x: u16) {
    for (i, ch) in s.chars().enumerate() {
        let cx = x + i as u16;
        if cx >= max_x || cx >= buf.area.x + buf.area.width {
            break;
        }
        if y < buf.area.y + buf.area.height {
            buf[(cx, y)].set_symbol(&ch.to_string()).set_style(style);
        }
    }
}
