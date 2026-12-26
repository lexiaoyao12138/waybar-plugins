pub mod audio;
pub mod bluetooth;
pub mod calendar;
pub mod clock;
pub mod media;
pub mod network;
pub mod quota;
pub mod weather;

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
