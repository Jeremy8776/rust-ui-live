use iced::{
    Element, Length, Task, Theme,
    widget::{button, checkbox, column, container, row, scrollable, text, text_input},
};
use rust_ui_live_core::{EditSession, LiveFile, Runtime};
use rust_ui_live_sample::{Options, SampleState, status::StatusWriter};
use std::{path::PathBuf, sync::Mutex, time::Duration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(options) =
        Options::parse(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../egui-preview/live.json"))
            .map_err(std::io::Error::other)?
    else {
        return Ok(());
    };
    let ready = Mutex::new(Some(Preview::new(options).map_err(std::io::Error::other)?));
    iced::application(
        move || {
            ready
                .lock()
                .expect("initial state")
                .take()
                .expect("one application boot")
        },
        Preview::update,
        Preview::view,
    )
    .title("Rust UI Live / Iced")
    .window_size([980.0, 720.0])
    .theme(Preview::theme)
    .subscription(|_| iced::time::every(Duration::from_millis(50)).map(|_| Message::Tick))
    .run()
    .map_err(Into::into)
}

struct Preview {
    runtime: Runtime,
    input: SampleState,
    status: Option<StatusWriter>,
    restore_scroll: Option<f32>,
}

#[derive(Clone, Debug)]
enum Message {
    Tick,
    Name(String),
    Add,
    Quick(bool),
    Selected(String),
    Scrolled(f32),
}

impl Preview {
    fn new(options: Options) -> Result<Self, String> {
        let input = rust_ui_live_sample::restore(options.restore_path.as_deref())?;
        let file = LiveFile::new(
            options.path,
            rust_ui_live_sample::schema(),
            rust_ui_live_sample::baseline(),
        )?;
        let runtime = Runtime::start(
            EditSession::new(file),
            options.watch,
            options.session_path,
            || {},
        )?;
        let restore_scroll = Some(input.scroll_y);
        Ok(Self {
            runtime,
            input,
            status: options.status_path.map(StatusWriter::new),
            restore_scroll,
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.runtime.close_requested() {
            return iced::exit();
        }
        if matches!(message, Message::Tick)
            && let Some(offset) = self.restore_scroll.take()
        {
            return iced::widget::operation::scroll_to(
                "sample-settings",
                iced::widget::operation::AbsoluteOffset { x: 0.0, y: offset },
            );
        }
        match message {
            Message::Tick => {}
            Message::Name(name) => self.input.name = name,
            Message::Add => self.input.counter = self.input.counter.saturating_add(1),
            Message::Quick(value) => self.input.quick_actions = value,
            Message::Selected(name) => self.input.selected = name,
            Message::Scrolled(offset) => self.input.scroll_y = offset,
        }
        Task::none()
    }

    fn number(&self, id: &str) -> f32 {
        self.runtime.snapshot().document.values[id]
            .as_f64()
            .expect("validated number") as f32
    }

    fn theme(&self) -> Theme {
        let state = self.runtime.snapshot();
        let colour = |id: &str| {
            let value = state.document.values[id]
                .as_str()
                .expect("validated colour");
            let component =
                |offset| u8::from_str_radix(&value[offset..offset + 2], 16).expect("validated hex");
            iced::Color::from_rgb8(component(1), component(3), component(5))
        };
        Theme::custom(
            "Live settings",
            iced::theme::Palette {
                background: colour("surface"),
                text: colour("text"),
                primary: colour("accent"),
                success: colour("accent"),
                danger: iced::Color::from_rgb8(160, 60, 30),
                warning: iced::Color::from_rgb8(170, 120, 20),
            },
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let state = self.runtime.snapshot();
        let size = self.number("font_size");
        let gap = self.number("row_spacing");
        let sidebar_width = self.number("sidebar_width");
        let mut navigation = column![text("Preferences").size(size + 3.0)].spacing(gap);
        for name in ["Workspace", "Appearance", "Shortcuts"] {
            navigation = navigation
                .push(button(text(name).size(size)).on_press(Message::Selected(name.into())));
        }
        navigation = navigation.push(text("Change the file. Keep your place.").size(size));
        let mut rows = column![].spacing(gap);
        let fixture = state.document.values["fixture"]
            .as_str()
            .expect("validated fixture");
        if fixture != "populated" {
            rows = rows.push(text(match fixture {
                "loading" => "Loading sample content...",
                "empty" => "No sample settings yet.",
                _ => "Sample error: nothing was changed.",
            }));
        }
        for index in 1..=if fixture == "populated" { 40 } else { 0 } {
            rows = rows.push(
                container(column![
                    text(format!("Setting {index:02}")).size(size),
                    text("Your input stays while presentation values change.").size(size)
                ])
                .padding(10),
            );
        }
        let content = column![
            text(
                state.document.values["heading"]
                    .as_str()
                    .expect("validated heading")
                    .to_owned()
            )
            .size(size + 9.0),
            text("Edit live.json in your usual editor and save.").size(size),
            text_input("Workspace name", &self.input.name)
                .size(size)
                .on_input(Message::Name)
                .id("workspace-name"),
            checkbox(self.input.quick_actions)
                .label("Show quick actions")
                .on_toggle(Message::Quick),
            row![
                button("Add one").on_press(Message::Add),
                text(format!("Counter: {}", self.input.counter)).size(size)
            ]
            .spacing(12),
            scrollable(rows)
                .id("sample-settings")
                .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
                .height(Length::Fill),
        ]
        .spacing(gap)
        .padding(20);
        let error = state.error.as_deref().unwrap_or("");
        let visible = state.document.values["sidebar_visible"]
            .as_bool()
            .expect("validated visibility");
        let body: Element<'_, Message> = if visible {
            row![
                container(navigation)
                    .padding(20)
                    .width(Length::Fixed(sidebar_width))
                    .height(Length::Fill),
                container(content).width(Length::Fill)
            ]
            .height(Length::Fill)
            .into()
        } else {
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        let output = column![
            row![
                text("Rust UI Live / Iced").size(size + 3.0),
                text(rust_ui_live_sample::BUILD_LABEL).size(size)
            ]
            .spacing(20)
            .padding(16),
            body,
            text(format!(
                "Revision {} | Process {} | {}{}",
                state.revision,
                std::process::id(),
                if state.dirty { "Preview | " } else { "" },
                error
            ))
            .size(13)
            .height(28),
        ];
        let observation = serde_json::json!({
            "schema_version":1, "framework":"iced", "build_label":rust_ui_live_sample::BUILD_LABEL,
            "pid":std::process::id(), "revision":state.revision, "accepted_revision":state.accepted_revision, "ui_revision":state.revision,
            "observation":"iced_view_built", "requested_sidebar_width":if visible { sidebar_width } else { 0.0 },
            "error":state.error, "dirty":state.dirty, "conflict":state.conflict,
            "values":state.document.values, "sample_state":self.input,
        });
        self.runtime.record_observation(observation.clone());
        if let Some(status) = &self.status {
            status.submit(observation);
        }
        container(output)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_retains_input_across_settings_changes() {
        let folder = std::env::temp_dir().join(format!("rust-ui-live-iced-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("settings.json");
        std::fs::write(&path, rust_ui_live_sample::BUNDLED).unwrap();
        let mut app = Preview::new(Options {
            path: path.clone(),
            watch: false,
            session_path: None,
            status_path: None,
            restore_path: None,
        })
        .unwrap();
        let _ = app.update(Message::Name("Keep my work".into()));
        let _ = app.update(Message::Add);
        let _ = app.update(Message::Selected("Shortcuts".into()));
        let _: Element<'_, Message> = app.view();
        let mut document = rust_ui_live_sample::baseline();
        document
            .values
            .insert("sidebar_width".into(), serde_json::json!(200));
        std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        app.runtime.reload();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while app.number("sidebar_width") != 200.0 {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let _: Element<'_, Message> = app.view();
        assert_eq!(app.input.name, "Keep my work");
        assert_eq!(app.input.counter, 1);
        assert_eq!(app.input.selected, "Shortcuts");
        drop(app);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
}
