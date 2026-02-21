use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

/// A widget that renders a vt100::Screen into a ratatui buffer.
///
/// This is the core rendering bridge: it iterates every cell in the vt100
/// screen grid and writes it into the ratatui Buffer with proper colors,
/// attributes, and wide character handling.
pub struct TerminalPane<'a> {
    screen: &'a vt100::Screen,
    show_cursor: bool,
}

impl<'a> TerminalPane<'a> {
    pub fn new(screen: &'a vt100::Screen) -> Self {
        Self {
            screen,
            show_cursor: true,
        }
    }

    pub fn show_cursor(mut self, show: bool) -> Self {
        self.show_cursor = show;
        self
    }
}

impl Widget for TerminalPane<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let rows = area.height as usize;
        let cols = area.width as usize;

        let cursor_pos = if self.show_cursor && !self.screen.hide_cursor() {
            Some(self.screen.cursor_position())
        } else {
            None
        };

        for row in 0..rows {
            for col in 0..cols {
                let cell = self.screen.cell(row as u16, col as u16);
                let Some(cell) = cell else { continue };

                // Skip wide char continuation cells to avoid double-write.
                if cell.is_wide_continuation() {
                    continue;
                }

                let x = area.x + col as u16;
                let y = area.y + row as u16;

                if x >= area.x + area.width || y >= area.y + area.height {
                    continue;
                }

                let ch = cell.contents();
                let display_char = if ch.is_empty() { " " } else { &ch };

                let mut fg = vt100_color_to_ratatui(cell.fgcolor());
                let mut bg = vt100_color_to_ratatui(cell.bgcolor());

                let mut style = Style::default();

                if cell.bold() {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.italic() {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }

                // Render cursor as reversed colors at cursor position.
                if let Some((crow, ccol)) = cursor_pos {
                    if row as u16 == crow && col as u16 == ccol {
                        std::mem::swap(&mut fg, &mut bg);
                        // Ensure cursor is visible even on default colors.
                        if fg == Color::Reset {
                            fg = Color::Black;
                        }
                        if bg == Color::Reset {
                            bg = Color::White;
                        }
                    }
                }

                style = style.fg(fg).bg(bg);

                let buf_cell = &mut buf[(x, y)];
                buf_cell.set_symbol(display_char);
                buf_cell.set_style(style);
            }
        }
    }
}

/// Convert a vt100 color to a ratatui color.
fn vt100_color_to_ratatui(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}
