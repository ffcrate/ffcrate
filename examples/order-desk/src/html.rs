use ffcrate::{Model, Scene, View, web::Dom};
use ffcrate_order_desk::{Lesson, OrderDesk};

fn main() {
    // docs:html
    let scene = OrderDesk::new(Lesson::Forms);
    let view = View {
        window: 1,
        route: "/".into(),
    };
    let dom = Dom::new(&scene.view(&Model::default(), &view));
    // docs:end
    println!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Order Desk</title><style>{}</style><main>{}</main></html>",
        dom.css(),
        dom.html()
    );
}
