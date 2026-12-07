use app_ui::stories::Storybook;
use ffcrate::{WindowSpec, desktop::Application};

fn main() -> Result<(), String> {
    let app = Application::new(Storybook);
    #[cfg(debug_assertions)]
    let app = app.devtools();
    #[cfg(all(debug_assertions, feature = "agent"))]
    let app = app.agent_from_launcher()?;
    app.run(WindowSpec::new("Project Storybook", "/", 900, 600))
}
