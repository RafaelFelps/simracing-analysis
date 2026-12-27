use dioxus::prelude::*;
use icons::{Check, ChevronDown};
use tw_merge::tw_merge;

/// `options` são pares (valor, texto).
#[component]
pub fn Select(
    #[props(into, optional)] class: Option<String>,
    value: String,
    options: Vec<(String, String)>,
    on_change: EventHandler<String>,
) -> Element {
    let mut open = use_signal(|| false);
    let text = options
        .iter()
        .find(|o| o.0 == value)
        .map_or("", |o| o.1.as_str())
        .to_string();
    let merged = tw_merge!(
        "w-full h-9 inline-flex items-center justify-between gap-2 rounded-md border border-input bg-input/30 px-3 text-sm text-left shadow-xs transition-colors hover:bg-input/50 outline-none focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]",
        class.as_deref().unwrap_or("")
    );
    rsx! {
        div {
            class: "relative",
            onkeydown: move |e| if e.key() == Key::Escape { open.set(false) },
            button {
                class: "{merged}",
                r#type: "button",
                aria_haspopup: "listbox",
                aria_expanded: "{open}",
                onclick: move |_| open.toggle(),
                span { class: "truncate", "{text}" }
                ChevronDown { class: "size-4 shrink-0 text-muted-foreground" }
            }
            if open() {
                div { class: "fixed inset-0 z-40", onclick: move |_| open.set(false) }
                ul {
                    role: "listbox",
                    class: "absolute left-0 top-full z-50 mt-1 max-h-72 min-w-full w-max max-w-80 overflow-auto rounded-md border bg-popover p-1 shadow-md animate-in fade-in-0 zoom-in-95",
                    for (v , t) in options.clone() {
                        li {
                            key: "{v}",
                            role: "option",
                            aria_selected: if v == value { "true" } else { "false" },
                            class: "group flex items-center gap-2 rounded-sm px-2 py-1.5 text-sm cursor-pointer transition-colors hover:bg-accent hover:text-accent-foreground",
                            onclick: move |_| {
                                open.set(false);
                                on_change.call(v.clone());
                            },
                            span { class: "truncate", "{t}" }
                            Check { class: "ml-auto size-4 shrink-0 text-muted-foreground opacity-0 group-aria-selected:opacity-100" }
                        }
                    }
                }
            }
        }
    }
}
