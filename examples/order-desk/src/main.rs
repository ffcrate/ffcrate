use ffcrate::{WindowSpec, desktop::Application};
use ffcrate_order_desk::{Lesson, OrderDesk};

fn main() -> Result<(), String> {
    let lesson = match std::env::args().nth(1) {
        Some(slug) => {
            Lesson::from_slug(&slug).ok_or_else(|| format!("Unknown checkpoint: {slug}"))?
        }
        None => Lesson::Forms,
    };
    Application::new(OrderDesk::new(lesson)).run(WindowSpec::new("Order Desk", "/", 600, 510))
}
