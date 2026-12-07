use alloc::{format, string::String, vec::Vec};

use crate::{
    Action, ActionKind, Align, Button, ButtonVariant, ColorRole, Field, InputKind, Model, Node,
    Select, SelectOption, SelectState, WindowCommand,
    phone::{COUNTRIES, Country, PhoneNumber},
    widgets::date_picker::derived_key,
};

/// State of a phone input, including the country picker. Store one per window.
pub struct PhoneInputState {
    number: PhoneNumber,
    select: SelectState,
}

impl PhoneInputState {
    pub fn new(value: &str, preferred: Country) -> Self {
        Self {
            number: PhoneNumber::read(value, preferred),
            select: SelectState::default(),
        }
    }

    pub fn number(&self) -> &PhoneNumber {
        &self.number
    }

    pub fn set_value(&mut self, value: &str, preferred: Country) {
        *self = Self::new(value, preferred);
    }

    pub fn load(model: &Model, window: u64, key: u64, initial: &str, preferred: Country) -> Self {
        let prefix = format!("phone:{window}:{key}");
        let preferred = Country::find(model.get(&format!("{prefix}:country"))).unwrap_or(preferred);
        let input = model
            .get(&format!("{prefix}:value"))
            .strip_prefix(':')
            .unwrap_or(initial);
        Self {
            number: PhoneNumber::read(input, preferred),
            select: SelectState::load(model, window, derived_key(key, 0)),
        }
    }

    pub fn store(&self, model: &mut Model, window: u64, key: u64) {
        let prefix = format!("phone:{window}:{key}");
        model.set(format!("{prefix}:country"), self.number.country.iso);
        model.set(
            format!("{prefix}:value"),
            format!(":{}", self.number.display()),
        );
        self.select.store(model, window, derived_key(key, 0));
    }
}

/// A national number field beside a searchable country-code selector.
pub struct PhoneInput {
    key: u64,
    action: u64,
    label: String,
    russian: bool,
    enabled: bool,
    required: bool,
    error: String,
}

impl PhoneInput {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        assert!(
            key != 0 && action != 0,
            "PhoneInput requires a stable key and action"
        );
        Self {
            key,
            action,
            label: label.into(),
            russian: false,
            enabled: true,
            required: false,
            error: String::new(),
        }
    }

    pub fn russian(mut self, russian: bool) -> Self {
        self.russian = russian;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = error.into();
        self
    }

    pub fn render(&self, state: &PhoneInputState) -> Node {
        let country = state.number.country;
        let mut selection = state.select.clone();
        selection.set_selected([country_id(country)]);
        let options = self.options();
        let picker = self
            .picker(&options)
            .trigger(
                Node::from(
                    Button::new(
                        self.country_key(),
                        self.action,
                        format!("{}  +{}  ▾", country.iso, country.dial),
                    )
                    .variant(ButtonVariant::Outline),
                )
                .height(36.0),
            )
            .render(&selection)
            .width(112.0);
        let number = Node::from(
            Field::new(self.key, self.action, &self.label)
                .kind(InputKind::Phone)
                .enabled(self.enabled)
                .required(self.required)
                .value(state.number.display())
                .placeholder(country.example_mask()),
        )
        .flex(1.0);
        Node::column()
            .gap(5.0)
            .child(
                Node::row()
                    .gap(6.0)
                    .align(Align::End)
                    .child(picker)
                    .child(number),
            )
            .children((!self.error.is_empty()).then(|| {
                Node::label()
                    .text(&self.error)
                    .color_role(ColorRole::Danger)
                    .font_size(12.0)
                    .wrap(true)
            }))
    }

    pub fn update(
        &self,
        state: &mut PhoneInputState,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        if !self.enabled || action.id != self.action {
            return false;
        }
        if action.kind == ActionKind::Change && action.target == self.key {
            state.number = PhoneNumber::read(&action.value, state.number.country);
            return true;
        }
        let options = self.options();
        state
            .select
            .set_selected([country_id(state.number.country)]);
        let handled = self
            .picker(&options)
            .update(&mut state.select, action, commands);
        if let Some(country) = state
            .select
            .selected()
            .first()
            .and_then(|&id| {
                COUNTRIES
                    .iter()
                    .copied()
                    .find(|&country| country_id(country) == id)
            })
            .filter(|country| *country != state.number.country)
        {
            state.number = PhoneNumber::national(country, state.number.digits());
            commands.push(WindowCommand::FocusWidget {
                window: action.window,
                target: self.key,
                select_all: false,
            });
        }
        handled
    }

    fn options(&self) -> Vec<SelectOption> {
        let mut countries = COUNTRIES.to_vec();
        countries.sort_unstable_by_key(|country| country.name(self.russian));
        countries
            .into_iter()
            .map(|country| {
                SelectOption::new(
                    country_id(country),
                    format!("{}  +{}", country.name(self.russian), country.dial),
                )
                .keywords(&format!("{} {}", country.iso, country.english_name()))
            })
            .collect()
    }

    fn country_key(&self) -> u64 {
        derived_key(self.key, 0)
    }

    fn picker<'a>(&self, options: &'a [SelectOption]) -> Select<'a> {
        let prompt = if self.russian {
            "Название страны или код"
        } else {
            "Country name or dialing code"
        };
        Select::new(
            self.country_key(),
            self.action,
            if self.russian {
                "Страна"
            } else {
                "Country"
            },
            options,
        )
        .search_field(
            Node::input()
                .placeholder(prompt)
                .height(34.0)
                .padding_xy(9.0, 5.0)
                .radius(6.0)
                .font_size(13.0)
                .background_role(ColorRole::Field)
                .border_role(ColorRole::Border),
        )
        .popup_width(330.0)
        .enabled(self.enabled)
    }
}

fn country_id(country: Country) -> u64 {
    let iso = country.iso.as_bytes();
    u64::from(u16::from_be_bytes([iso[0], iso[1]]))
}
