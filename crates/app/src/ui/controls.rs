use dioxus::prelude::*;
use tw_merge::tw_merge;

#[component]
pub fn Switch(checked: bool, #[props(into)] label: String, on_change: EventHandler<bool>) -> Element {
    let (track, thumb) = if checked {
        ("bg-primary", "translate-x-4")
    } else {
        ("bg-input", "translate-x-0")
    };
    rsx! {
        button {
            r#type: "button",
            role: "switch",
            aria_checked: "{checked}",
            aria_label: "{label}",
            class: "inline-flex h-5 w-9 shrink-0 items-center rounded-full border-2 border-transparent transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 {track}",
            onclick: move |_| on_change.call(!checked),
            span { class: "block size-4 rounded-full bg-foreground shadow transition-transform {thumb}" }
        }
    }
}

/// `items` são pares (valor, texto).
#[component]
pub fn Tabs(
    #[props(into, optional)] class: Option<String>,
    value: String,
    items: Vec<(String, String)>,
    on_change: EventHandler<String>,
) -> Element {
    let merged = tw_merge!(
        "inline-flex h-9 w-fit items-center rounded-lg bg-muted p-[3px] text-muted-foreground",
        class.as_deref().unwrap_or("")
    );
    rsx! {
        div { class: "{merged}", role: "tablist",
            for (v , t) in items {
                button {
                    key: "{v}",
                    r#type: "button",
                    role: "tab",
                    aria_selected: if v == value { "true" } else { "false" },
                    class: "inline-flex h-full flex-1 items-center justify-center rounded-md border border-transparent px-3 text-sm font-medium whitespace-nowrap transition-all text-foreground/60 hover:text-foreground aria-selected:border-input aria-selected:bg-background aria-selected:text-foreground aria-selected:shadow-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50",
                    onclick: move |_| on_change.call(v.clone()),
                    "{t}"
                }
            }
        }
    }
}

#[component]
pub fn Slider(value: f64, min: f64, max: f64, step: f64, on_change: EventHandler<f64>) -> Element {
    rsx! {
        input {
            r#type: "range",
            class: "w-full min-w-0 cursor-pointer overflow-hidden bg-transparent text-xl outline-none",
            min: "{min}",
            max: "{max}",
            step: "{step}",
            value: "{value}",
            oninput: move |e| if let Ok(v) = e.value().parse() { on_change.call(v) },
        }
    }
}

#[component]
pub fn Input(value: String, #[props(into)] placeholder: String, on_change: EventHandler<String>) -> Element {
    rsx! {
        input {
            class: "h-9 w-full min-w-0 rounded-md border border-input bg-input/30 px-3 text-sm shadow-xs outline-none transition-colors placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]",
            value: "{value}",
            placeholder: "{placeholder}",
            aria_label: "{placeholder}",
            oninput: move |e| on_change.call(e.value()),
        }
    }
}
