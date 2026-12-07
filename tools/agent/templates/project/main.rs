use app_ui::App;
use ffcrate::{WindowSpec, desktop::Application};

fn main() -> Result<(), String> {
    let app = Application::new(App);
    #[cfg(debug_assertions)]
    let app = app.devtools();
    #[cfg(all(debug_assertions, feature = "agent"))]
    let app = app.agent_from_launcher()?;
    app.run(WindowSpec::new(env!("CARGO_PKG_NAME"), "/", 700, 500))
}
