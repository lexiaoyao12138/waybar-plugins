pub mod audio;
pub mod bluetooth;
pub mod calendar;
pub mod clock;
pub mod media;
pub mod network;
pub mod quota;
pub mod weather;

pub const PANEL_PADDING: u32 = 14;
const PANEL_INSETS: u32 = 2 * PANEL_PADDING;
const INPUT_HEIGHT: u32 = 32;
const PICKER_GAP: u32 = 10;
const PICKER_HEADER: u32 = 32;
const PICKER_TOP: u32 = PANEL_INSETS + PICKER_HEADER + INPUT_HEIGHT + 2 * PICKER_GAP;
const RESULT_HEIGHT: u32 = 50;
const RESULT_LIMIT: usize = 6;

fn results_height(count: usize) -> u32 {
    RESULT_HEIGHT * count.clamp(1, RESULT_LIMIT) as u32
}

fn panel_list<'u, 'a>(
    ui: &'u mut cpui::Ui<'a>,
    count: usize,
    visible: usize,
) -> cpui::List<'u, 'a> {
    let list = ui.list(count).fill();
    if count > visible {
        list.scrollbar_gutter()
    } else {
        list
    }
}

fn panel_scroll<'u, 'a>(ui: &'u mut cpui::Ui<'a>, overflow: bool) -> cpui::Container<'u, 'a> {
    let body = ui.scroll().w_fill().h_fill();
    if overflow {
        body.scrollbar_gutter()
    } else {
        body
    }
}

fn media_title(
    ui: &mut cpui::Ui<'_>,
    title: &str,
    size: f32,
    weight: cpui::FontWeight,
    color: cpui::Color,
) -> bool {
    let (_, response) = ui.row().w_fill().children_with_response(|ui| {
        ui.text(title)
            .w_fill()
            .truncate()
            .text_size(size)
            .font_weight(weight)
            .text_color(color);
    });
    let mut font = cpui::Font::ui(size);
    font.weight = weight;
    let width = response.rect().w;
    if width <= 0.0 || ui.font_system().measure(font, title) <= width {
        return response.clicked();
    }
    let mut palette = ui.theme();
    palette.tooltip = palette.background.mix(palette.foreground, 0.16);
    palette.tooltip_foreground = palette.foreground;
    palette.radius_sm = 8.0;
    ui.with_theme(palette, |ui| {
        ui.tooltip_with(&response, title)
            .delay(std::time::Duration::from_millis(450));
    });
    response.clicked()
}
