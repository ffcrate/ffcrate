use ffcrate::{Canvas, Color, ImageFit, Point, Rect, Size, Ui};
use ffcrate_html::{Document, Renderer};

#[derive(Default)]
struct Recording(Vec<(String, f32, f32)>);

impl Canvas for Recording {
    fn fill(&mut self, _: Rect, _: Color, _: f32) {}
    fn text(&mut self, at: Point, text: &str, _: &str, size: f32, _: bool, _: Color) {
        self.0.push((text.into(), at.y, size));
    }
    fn measure_text(&mut self, text: &str, _: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size * 0.52
    }
    fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
    fn push_clip(&mut self, _: Rect) {}
    fn pop_clip(&mut self) {}
}

#[test]
fn lesson_text_keeps_indices_empty_paragraphs_and_discontinuous_list_numbers() {
    let document = Document::parse("<p>H<sub><strong>2</strong></sub>O</p><p></p>+        <ol start=\"0\" reversed><li>Alpha<li>Beta</ol><script>Never executed</script>").unwrap();
    let root = Renderer::new(1, 340.0)
        .lesson_markup(true)
        .render(&document);
    let mut canvas = Recording::default();
    Ui::new().paint(&root, Size::new(340.0, 300.0), &mut canvas);
    let sized = |value: &str| canvas.0.iter().find(|(text, _, _)| text == value).unwrap();
    assert!(sized("2").2 < sized("H").2);
    assert!(sized("0.").1 > sized("H").1 + 16.0);
    assert!(sized("-1.").1 > sized("0.").1);
    assert!(!canvas.0.iter().any(|(text, _, _)| text.contains("Never")));
}

#[test]
fn decoded_urls_and_named_entities_survive_html_tokenization() {
    let document = Document::parse("<p>Snow &amp; ice &NotEqualTilde; &#x1F327;+        <a href=\"https://example.com/a?b=1&amp;c=2\">Link</a>").unwrap();
    let paragraph = document.root.elements().next().unwrap();
    assert!(paragraph.text().starts_with("Snow & ice ≂̸ 🌧"));
    assert_eq!(
        paragraph.elements().next().unwrap().attribute("href"),
        Some("https://example.com/a?b=1&c=2")
    );
}
