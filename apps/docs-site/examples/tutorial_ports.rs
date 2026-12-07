mod pizza {
    // docs:pizza-translator
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    #[component]
    fn pizza_translator(cx: &mut Scope<'_>) -> Node {
        let phrase = use_state(String::new);
        let edit = on(ActionKind::Change, |e| {
            phrase.set(e, e.action.value.clone())
        });
        let pizza = phrase
            .get()
            .split(' ')
            .map(|word| if word.is_empty() { "" } else { "🍕" });
        view! {
            <View>
                <Field action={edit} label="Phrase" value={phrase.get()}/>
                <Text text={pizza.collect::<Vec<_>>().join(" ")}/>
            </View>
        }
    }
    // docs:end
}

mod sections {
    // docs:contact-sections
    use ffcrate::{Node, view};

    struct Contact {
        id: u64,
        name: String,
    }

    struct Section {
        id: u64,
        title: String,
        contacts: Vec<Contact>,
    }

    fn contacts(sections: &[Section]) -> Node {
        view! {
            <ScrollView class="flex-1">
                {sections.iter().map(|section| view! {
                    <View key={section.id}>
                        <Heading level={2}>{section.title}</Heading>
                        {section.contacts.iter().map(|contact| view! {
                            <Text key={contact.id}>{contact.name}</Text>
                        })}
                    </View>
                })}
            </ScrollView>
        }
    }
    // docs:end
}

mod movies {
    // docs:movie-list
    use ffcrate::{Node, Resource, component, view};

    type Movies = Result<Vec<(u64, String)>, String>;

    #[component]
    fn movie_list(request: &Resource<Movies>) -> Node {
        view! {
            <Suspense fallback={<Text>Loading films...</Text>}>
                {movie_rows(request.read()?.as_ref())}
            </Suspense>
        }
    }

    fn movie_rows(result: &Movies) -> Node {
        result.as_ref().map_or_else(
            |error| view! { <Text>{error}</Text> },
            |movies| {
                view! {
                    <ScrollView>
                        {movies.iter().map(|(id, title)| view! { <Text key={*id}>{title}</Text> })}
                    </ScrollView>
                }
            },
        )
    }
    // docs:end

    #[cfg(feature = "web")]
    #[test]
    fn movie_list_renders_pending_ready_empty_and_error() {
        use ffcrate::{Model, View, hooks::Scope, web::Dom};

        let model = Model::default();
        let view = View {
            window: 1,
            route: "/movies/".into(),
        };
        let render = |request| {
            let tree = Scope::render(&model, &view, 1, |cx| movie_list(cx, request));
            Dom::new(&tree).html()
        };

        let (movies, finish) = Resource::pending();
        assert!(render(&movies).contains("Loading films..."));
        finish.complete(Ok(vec![(1, "The Matrix".into())]));
        let html = render(&movies);
        assert!(html.contains("The Matrix"));
        assert!(!html.contains("Loading films..."));

        let (empty, finish) = Resource::pending();
        finish.complete(Ok(Vec::new()));
        assert!(!render(&empty).contains("Loading films..."));

        let (failed, finish) = Resource::pending();
        finish.complete(Err("Request failed".into()));
        let html = render(&failed);
        assert!(html.contains("Request failed"));
        assert!(!html.contains("Loading films..."));
    }
}

mod products {
    // docs:product-filter
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    type Product<'a> = (u64, &'a str, bool);

    #[component]
    fn product_filter(cx: &mut Scope<'_>, products: &[Product<'_>]) -> Node {
        let query = use_state(String::new);
        let in_stock = use_state(|| false);
        let edit = on(ActionKind::Change, |e| query.set(e, e.action.value.clone()));
        let toggle = on_press(|e| in_stock.update(e, |checked| !checked));
        let needle = query.get().to_lowercase();
        let rows = products
            .iter()
            .filter(|(_, name, stock)| {
                name.to_lowercase().contains(&needle) && (!*in_stock.get() || *stock)
            })
            .map(|&(id, name, _)| view! { <Text key={id} text={name}/> });
        view! {
            <View class="p-3 gap-2">
                <Field action={edit} label="Search" value={query.get()}/>
                <Checkbox action={toggle} label="In stock only" state={*in_stock.get()}/>
                {rows}
            </View>
        }
    }
    // docs:end
}

mod picker {
    // docs:pick-photo
    use ffcrate::{ActionKind::*, Node, PhotoPicker, WindowCommand, component, hooks::Scope, view};

    #[component]
    fn pick_photo(cx: &mut Scope<'_>) -> Node {
        let source = use_state(String::new);
        let error = use_state(String::new);
        let picked = on([FilesSelected, TaskFailed], |e| {
            if e.action.kind == TaskFailed {
                error.set(e, e.action.value.clone());
            } else if let Some(photo) = e.action.selected_files().into_iter().next() {
                if source.get().starts_with("blob:") {
                    e.commands
                        .push(WindowCommand::ReleaseFile(source.get().clone()));
                }
                source.set(e, photo.source);
                error.set(e, String::new());
            }
        });
        let choose = on_press(|e| {
            e.commands.push(WindowCommand::ChoosePhotos {
                action: picked,
                picker: PhotoPicker::new("Choose a photo"),
            })
        });
        view! {
            <View>
                {if source.get().is_empty() {
                    <Text text="No photo selected"/>
                } else {
                    <Image src={source.get()} accessible_name="Selected photo" class="object-contain w-56 h-40"/>
                }}
                <Button action={choose} label="Choose a photo"/>
                {if !error.get().is_empty() { <Text text={error.get()}/> }}
            </View>
        }
    }
    // docs:end
}

mod name_card {
    // docs:word-pair
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn word_pair(cx: &mut Scope<'_>, initial: &str, next_pair: impl Fn() -> String) -> Node {
        let name = use_state(|| initial.to_owned());
        let next = on_press(|e| name.set(e, next_pair()));
        view! {
            <View class="items-center gap-3">
                <Text class="rounded-lg p-4 bg-accent text-on-accent text-xl"
                      text={name.get()}/>
                <Button action={next} label="Next"/>
            </View>
        }
    }
    // docs:end
}

mod water {
    // docs:water-counter
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn water_counter(cx: &mut Scope<'_>) -> Node {
        let glasses = use_state(|| 0u32);
        let add = on_press(|e| glasses.update(e, |count| (count + 1).min(10)));
        let count = *glasses.get();
        view! {
            <View class="gap-3">
                {if count > 0 { <Text text={format!("{count} glasses")}/> }}
                <Button action={add} enabled={count < 10} label="Add glass"/>
            </View>
        }
    }
    // docs:end
}

mod filtered_rows {
    // docs:filtered-rows
    use ffcrate::{Node, view};

    type Task<'a> = (u64, &'a str, bool);

    fn completed_tasks(tasks: &[Task<'_>]) -> Node {
        let rows = tasks
            .iter()
            .filter(|(_, _, done)| *done)
            .map(|&(id, label, _)| view! { <Text key={id} text={label}/> });
        view! { <View>{rows}</View> }
    }
    // docs:end
}

mod landmarks {
    // docs:favorite-places
    use ffcrate::{Node, component, hooks::Scope, view};

    type Place<'a> = (u64, &'a str, bool);

    #[component]
    fn favorite_places(cx: &mut Scope<'_>, places: &[Place<'_>]) -> Node {
        let only = use_state(|| false);
        let toggle = on_press(|e| only.update(e, |checked| !checked));
        let rows = places
            .iter()
            .filter(|(_, _, favorite)| !*only.get() || *favorite)
            .map(|&(id, name, _)| view! { <Text key={id} text={name}/> });
        view! {
            <View class="flex-1 gap-2">
                <Switch action={toggle} label="Favorites only" checked={*only.get()}/>
                <ScrollView class="flex-1">{rows}</ScrollView>
            </View>
        }
    }
    // docs:end
}

mod navigation {
    // docs:push-details
    use ffcrate::{NavigationStack, Node, component, hooks::Scope, view};

    #[component]
    fn routes(cx: &mut Scope<'_>) -> Node {
        let mut stack = NavigationStack::load(cx.model(), cx.window(), "tutorial", "/");
        let open = on_press(|e| {
            stack.push(e.model, "/details");
        });
        let back = on_press(|e| {
            stack.pop(e.model);
        });
        stack.render(|page| match page.route() {
            "/details" => view! {
                <View class="gap-2">
                    <Heading level={1} text="Details"/>
                    <Button action={open} label="Open Details again"/>
                    <Button action={back} label="Go back"/>
                </View>
            },
            _ => view! { <Button action={open} label="Open Details"/> },
        })
    }
    // docs:end
}

mod drag {
    // docs:drag-horizontal
    use ffcrate::{ActionKind::*, Gesture, Node, component, gesture_config, hooks::Scope, view};

    #[component]
    fn drag_horizontal(cx: &mut Scope<'_>) -> Node {
        let origin = use_state(|| 0.0f32);
        let offset = use_state(|| 0.0f32);
        let pan = on([PanMove, PanEnd, Cancel], |e| {
            let committed = *origin.get();
            let x = if e.action.kind == Cancel {
                committed
            } else {
                committed + e.action.delta.x
            };
            offset.set(e, x);
            if e.action.kind == PanEnd {
                origin.set(e, x);
            }
        });
        let config = gesture_config!(pan_activation_x: [-12.0, 12.0], pan_failure_y: [-10.0, 10.0], max_pointers: 1);
        view! {
            <GestureDetector action={pan} gestures={Gesture::PAN} gesture_config={config}
                translate={(*offset.get(), 0.0)} class="w-16 h-16 bg-blue-500"/>
        }
    }
    // docs:end
}

mod width {
    // docs:animate-width
    use ffcrate::{Animate, Easing, Node, Transition, component, hooks::Scope, view};

    #[component]
    fn animate_width(cx: &mut Scope<'_>) -> Node {
        let width = use_state(|| 80.0f32);
        let grow = on_press(|e| width.update(e, |value| (value + 32.0).min(240.0)));
        let timing = Transition::new(Animate::Width, 300).easing(Easing::Linear);
        view! {
            <View class="gap-3 items-start">
                <View key={cx.action("bar")} class="h-8 rounded bg-accent"
                      width={*width.get()} transition={timing}/>
                <Button action={grow} label="Grow"/>
            </View>
        }
    }
    // docs:end
}

mod utilities {
    // docs:centered-label
    use ffcrate::{Node, view};

    fn centered_label() -> Node {
        view! {
            <View class="flex flex-1 items-center justify-center bg-white">
                <Text class="text-xl font-bold text-blue-500" text="Ready to ship"/>
            </View>
        }
    }
    // docs:end
}
