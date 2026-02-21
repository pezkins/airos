use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

/// Tab info passed to the widget for rendering.
pub struct TabInfo {
    pub name: String,
    pub active: bool,
    pub running: bool,
    /// True if this agent is for an external project (different dot color).
    pub external: bool,
}

/// A horizontal tab bar widget that renders agent session tabs.
pub struct TabBar<'a> {
    tabs: &'a [TabInfo],
}

impl<'a> TabBar<'a> {
    pub fn new(tabs: &'a [TabInfo]) -> Self {
        Self { tabs }
    }
}

impl Widget for TabBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.height == 0 || area.width == 0 {
            return;
        }

        // Fill background
        let bg_style = Style::default().fg(Color::DarkGray).bg(Color::Black);
        for x in area.x..area.x + area.width {
            buf[(x, area.y)].set_symbol(" ").set_style(bg_style);
        }

        let mut x = area.x + 1;

        for tab in self.tabs {
            let status_char = if tab.running { "●" } else { "○" };
            let dot_color = if tab.external {
                Color::Magenta
            } else {
                Color::Green
            };

            let name_part = format!(" {} ", tab.name);
            let dot_part = format!("{} ", status_char);
            let label_width = name_part.len() as u16 + dot_part.len() as u16;

            if x + label_width > area.x + area.width {
                break;
            }

            let name_style = if tab.active {
                Style::default()
                    .fg(Color::White)
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray).bg(Color::Black)
            };

            // Render name
            for (i, ch) in name_part.chars().enumerate() {
                let cx = x + i as u16;
                if cx < area.x + area.width {
                    buf[(cx, area.y)]
                        .set_symbol(&ch.to_string())
                        .set_style(name_style);
                }
            }

            // Render dot with scope color
            let dot_x = x + name_part.len() as u16;
            let dot_bg = if tab.active {
                Color::DarkGray
            } else {
                Color::Black
            };
            let dot_style = Style::default().fg(dot_color).bg(dot_bg);
            for (i, ch) in dot_part.chars().enumerate() {
                let cx = dot_x + i as u16;
                if cx < area.x + area.width {
                    buf[(cx, area.y)]
                        .set_symbol(&ch.to_string())
                        .set_style(dot_style);
                }
            }

            x += label_width;

            // Separator
            if x < area.x + area.width {
                buf[(x, area.y)]
                    .set_symbol("│")
                    .set_style(Style::default().fg(Color::DarkGray));
                x += 1;
            }
        }

        // [+] button at the end
        let plus = " [+] ";
        let plus_width = plus.len() as u16;
        if x + plus_width <= area.x + area.width {
            let plus_style = Style::default().fg(Color::Green).bg(Color::Black);
            for (i, ch) in plus.chars().enumerate() {
                buf[(x + i as u16, area.y)]
                    .set_symbol(&ch.to_string())
                    .set_style(plus_style);
            }
        }
    }
}
